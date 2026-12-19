// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! A compiled Life circuit and the netlist -> Life pass.

use crate::cells::Cells;
use crate::grid::Grid;
use crate::synth::{build_labeled, eater_for_output, part_cells, Dir, Part, Rect, Wire};
use std::collections::HashMap;
use gh_netlist::Netlist;
use gh_pass::{Ctx, Error, Ir, Observation, Pass, Result};

/// Where an output is read: any live cell in `rect` during the reading window = 1.
#[derive(Debug, Clone)]
pub struct Probe {
    pub name: String,
    pub rect: Rect,
}

#[derive(Debug, Clone)]
pub struct LifeCircuit {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub parts: Vec<Part>,
    pub probes: Vec<Probe>,
    /// Every intermediate signal, for debugging and visualisation.
    pub wires: Vec<Wire>,
    /// Label of each part (index into `labels`), from [`compile_labeled`].
    pub part_labels: Vec<Option<usize>>,
    /// Distinct labels, in order of first use.
    pub labels: Vec<String>,
    /// Generations after which every output stream has reached its probe.
    pub settle: u64,
}

impl LifeCircuit {
    /// Initial cells for the given input values.
    pub fn cells(&self, inputs: &[bool]) -> Cells {
        let mut c = Cells::new();
        for p in &self.parts {
            if let Part::Switch { input, .. } = p {
                if inputs[*input] {
                    continue;
                }
            }
            c.union_with(&part_cells(p));
        }
        c
    }

    pub fn bbox(&self) -> Rect {
        let c = self.cells(&vec![false; self.inputs.len()]);
        let (x0, y0, x1, y1) = c.bbox().unwrap_or((0, 0, 0, 0));
        self.probes.iter().fold(Rect { x0, y0, x1, y1 }, |r, p| Rect {
            x0: r.x0.min(p.rect.x0),
            y0: r.y0.min(p.rect.y0),
            x1: r.x1.max(p.rect.x1),
            y1: r.y1.max(p.rect.y1),
        })
    }

    /// A grid holding the circuit (with room for everything it emits).
    pub fn grid(&self, inputs: &[bool]) -> Grid {
        let r = self.bbox();
        let mut g = Grid::new(r.x0 - 40, r.y0 - 40, (r.x1 - r.x0 + 81) as usize, (r.y1 - r.y0 + 81) as usize);
        g.add(&self.cells(inputs));
        g
    }

    /// Simulate and read the outputs.
    pub fn run(&self, inputs: &[bool]) -> Vec<bool> {
        let mut g = self.grid(inputs);
        g.run(self.settle);
        let mut seen = vec![false; self.probes.len()];
        for _ in 0..60 {
            g.step();
            for (i, p) in self.probes.iter().enumerate() {
                seen[i] |= g.count_in(p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1) > 0;
            }
        }
        seen
    }

    /// Wires whose simulated value differs from the expression they should
    /// carry (empty for a correct circuit).
    pub fn wrong_wires(&self, inputs: &[bool]) -> Vec<(Wire, bool)> {
        let mut g = self.grid(inputs);
        g.run(self.settle);
        let mut seen = vec![false; self.wires.len()];
        for _ in 0..60 {
            g.step();
            for (i, w) in self.wires.iter().enumerate() {
                seen[i] |= g.count_in(w.rect.x0, w.rect.y0, w.rect.x1, w.rect.y1) > 0;
            }
        }
        self.wires
            .iter()
            .zip(seen)
            .filter(|(w, s)| w.expr.eval(inputs) != *s)
            .map(|(w, s)| (w.clone(), s))
            .collect()
    }

    pub fn to_rle(&self, inputs: &[bool]) -> String {
        self.cells(inputs).to_rle()
    }
}

/// A circuit input fed live: instead of its gun, the glider that gun would
/// fire is written into the grid (OR-ed in) after every generation `g` with
/// `g % 30 == phase` while the input is 1. Each use of an input in the
/// circuit has its own gun, so an input can have several injections.
#[derive(Debug, Clone)]
pub struct Injection {
    pub input: usize,
    pub phase: u64,
    pub cells: Cells,
}

impl LifeCircuit {
    /// Index pairs (gun, switch) of the parts that make up circuit inputs.
    fn input_parts(&self) -> Vec<(usize, usize)> {
        let mut pairs = vec![];
        for (si, p) in self.parts.iter().enumerate() {
            let Part::Switch { dir, x, y, .. } = *p else { continue };
            let (ox, oy) = crate::synth::switch_offset(dir);
            let gun = self.parts.iter().position(|g| {
                matches!(*g, Part::Gun { dir: d, x: gx, y: gy, .. } if d == dir && gx + ox == x && gy + oy == y)
            });
            pairs.push((gun.expect("every switch sits in front of its input's gun"), si));
        }
        pairs
    }

    /// The pattern without the inputs' guns and switches: run it with
    /// [`LifeCircuit::injections`] to feed inputs that change while it runs.
    pub fn live_cells(&self) -> Cells {
        let skip: Vec<usize> = self.input_parts().into_iter().flat_map(|(g, s)| [g, s]).collect();
        let mut c = Cells::new();
        for (i, p) in self.parts.iter().enumerate() {
            if !skip.contains(&i) {
                c.union_with(&part_cells(p));
            }
        }
        c
    }

    /// A grid holding [`LifeCircuit::live_cells`] (the same area as [`LifeCircuit::grid`]).
    pub fn live_grid(&self) -> Grid {
        let r = self.bbox();
        let mut g = Grid::new(r.x0 - 40, r.y0 - 40, (r.x1 - r.x0 + 81) as usize, (r.y1 - r.y0 + 81) as usize);
        g.add(&self.live_cells());
        g
    }

    /// For every input gun, the glider it fires, caught just past its switch
    /// (before anything else touches the stream), and when.
    pub fn injections(&self) -> Vec<Injection> {
        self.input_parts()
            .into_iter()
            .map(|(gi, si)| {
                let Part::Switch { input, dir, x: sx, y: sy } = self.parts[si] else { unreachable!() };
                let gun = part_cells(&self.parts[gi]);
                let mut g = Grid::around(&gun, 120);
                // Past the switch eater and its clearance, still inside the
                // input's own segment (it ends 90 cells along from the gun);
                // the glider before it is 15 cells further on.
                let (gx, gy) = match self.parts[gi] {
                    Part::Gun { x, y, .. } => (x, y),
                    _ => unreachable!(),
                };
                let base = crate::synth::along(dir, (gx, gy));
                let switch = crate::synth::along(dir, (sx, sy)) - base;
                let (lo, hi) = (switch + 6, switch + 16);
                for gen in 1..=400u64 {
                    g.step();
                    if gen < 200 {
                        continue;
                    }
                    let near: Vec<(i64, i64)> = g
                        .cells()
                        .0
                        .into_iter()
                        .filter(|&p| (switch..=hi + 4).contains(&(crate::synth::along(dir, p) - base)))
                        .collect();
                    if near.len() == 5 && near.iter().all(|&p| (lo..=hi).contains(&(crate::synth::along(dir, p) - base))) {
                        return Injection { input, phase: gen % 30, cells: Cells::from_iter(near) };
                    }
                }
                panic!("the gun of input {input} fires no glider past its switch")
            })
            .collect()
    }
}

/// A circuit running with live inputs: the software model of what the Life
/// computer's hardware does (see `gh-fpga`).
pub struct LiveRun {
    pub grid: Grid,
    pub injections: Vec<Injection>,
    pub probes: Vec<Probe>,
}

impl LiveRun {
    pub fn new(c: &LifeCircuit) -> LiveRun {
        LiveRun { grid: c.live_grid(), injections: c.injections(), probes: c.probes.clone() }
    }

    /// One generation, then the gliders of the inputs that are 1.
    pub fn step(&mut self, inputs: &[bool]) {
        self.grid.step();
        let phase = self.grid.generation % 30;
        for inj in &self.injections {
            if inj.phase == phase && inputs[inj.input] {
                self.grid.add(&inj.cells);
            }
        }
    }

    /// Which probes see a live cell now.
    pub fn probe(&self) -> Vec<bool> {
        self.probes.iter().map(|p| self.grid.count_in(p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1) > 0).collect()
    }

    /// Hold `inputs` for `settle` generations, then read the outputs over
    /// `window` more, as [`LifeCircuit::run`] does.
    pub fn sample(&mut self, inputs: &[bool], settle: u64, window: u64) -> Vec<bool> {
        for _ in 0..settle {
            self.step(inputs);
        }
        let mut seen = vec![false; self.probes.len()];
        for _ in 0..window {
            self.step(inputs);
            for (s, p) in seen.iter_mut().zip(self.probe()) {
                *s |= p;
            }
        }
        seen
    }
}

/// Compile a netlist into a Life circuit.
pub fn compile(n: &Netlist) -> Result<LifeCircuit> {
    compile_labeled(n, &HashMap::new())
}

/// Bounding box of a part's cells.
pub fn part_rect(p: &Part) -> Rect {
    let (x0, y0, x1, y1) = part_cells(p).bbox().unwrap_or((0, 0, 0, 0));
    Rect { x0, y0, x1, y1 }
}

/// Like [`compile`], recording for every part which label it belongs to:
/// `labels` maps signal names (inputs or defined signals) to a label, e.g. the
/// source function that computed the signal. A part placed for an unlabelled
/// intermediate signal takes the label of the nearest labelled signal using it.
pub fn compile_labeled(n: &Netlist, labels: &HashMap<String, String>) -> Result<LifeCircuit> {
    let (exprs, signals) = n.signal_exprs()?;
    let mut label_names: Vec<String> = Vec::new();
    let mut by_ptr: HashMap<*const gh_netlist::Expr, u32> = HashMap::new();
    let names = n.inputs.iter().chain(n.defs.iter().map(|(s, _)| s));
    for sig in names {
        let (Some(l), Some(e)) = (labels.get(sig), signals.get(sig)) else { continue };
        let id = match label_names.iter().position(|x| x == l) {
            Some(i) => i,
            None => {
                label_names.push(l.clone());
                label_names.len() - 1
            }
        };
        by_ptr.entry(std::rc::Rc::as_ptr(e)).or_insert(id as u32);
    }
    let label = |e: &gh_netlist::Expr| by_ptr.get(&(e as *const _)).copied();
    let mut parts = vec![];
    let mut part_labels = vec![];
    let mut probes = vec![];
    let mut wires = vec![];
    let mut next_x = 0i64;
    let mut max_y = 0i64;
    for (name, e) in n.outputs.iter().zip(&exprs) {
        let built = build_labeled(e, Dir::SE, &label);
        // Place each output's circuit to the right of the previous one, tops aligned.
        let (probe_rect, mut placed_parts, rect) = match built {
            Some(b) => {
                let b = b.translate_to(next_x, 0);
                let (probe, eater, eater_rect) = eater_for_output(&b);
                wires.extend(b.wires.iter().cloned());
                let mut ps = b.parts.clone();
                ps.push(eater);
                part_labels.extend(b.tags.iter().map(|t| t.map(|t| t as usize)));
                part_labels.push(label(e).map(|t| t as usize));
                (probe, ps, b.bbox.union_rect(probe).union_rect(eater_rect))
            }
            None => {
                // Constant 0: a probe with nothing ever arriving.
                let r = Rect { x0: next_x, y0: 0, x1: next_x + 8, y1: 8 };
                (r, vec![], r)
            }
        };
        parts.append(&mut placed_parts);
        probes.push(Probe { name: name.clone(), rect: probe_rect });
        next_x = rect.x1 + 30;
        max_y = max_y.max(rect.y1);
    }
    if parts.is_empty() && n.outputs.is_empty() {
        return Err(Error::new("life", "the netlist has no outputs"));
    }
    // Every stream moves down one cell per 4 generations; add start-up slack.
    let settle = 4 * (max_y.max(0) as u64 + 100) + 300;
    Ok(LifeCircuit {
        inputs: n.inputs.clone(),
        outputs: n.outputs.clone(),
        parts,
        probes,
        wires,
        part_labels,
        labels: label_names,
        settle,
    })
}

/// The netlist -> Game of Life lowering as a pipeline pass.
pub struct NetlistToLife;

impl Pass for NetlistToLife {
    type In = Netlist;
    type Out = LifeCircuit;
    fn name(&self) -> &'static str {
        "netlist-to-life"
    }
    fn run(&self, input: Netlist, _ctx: &mut Ctx) -> Result<LifeCircuit> {
        compile(&input)
    }
}

impl Ir for LifeCircuit {
    const NAME: &'static str = "life";

    fn verify(&self) -> Result<()> {
        if self.probes.len() != self.outputs.len() {
            return Err(Error::new("life", "one probe per output expected"));
        }
        Ok(())
    }

    fn pretty(&self) -> String {
        let r = self.bbox();
        let mut s = format!(
            "# Life circuit: {} inputs, {} outputs, {} parts, {}x{} cells, settles in {} generations\n",
            self.inputs.len(),
            self.outputs.len(),
            self.parts.len(),
            r.x1 - r.x0 + 1,
            r.y1 - r.y0 + 1,
            self.settle
        );
        for p in &self.probes {
            s.push_str(&format!("# output {} read at {:?}\n", p.name, p.rect));
        }
        s.push_str(&self.to_rle(&vec![true; self.inputs.len()]));
        s
    }

    /// Input values in order (non-zero = 1); observation = output values,
    /// read off a simulation of the pattern.
    fn interpret(&self, input: &[u64], _fuel: u64) -> Result<Observation> {
        if input.len() != self.inputs.len() {
            return Err(Error::new("life", format!("expected {} inputs", self.inputs.len())));
        }
        let bits: Vec<bool> = input.iter().map(|&x| x != 0).collect();
        Ok(self.run(&bits).into_iter().map(u64::from).collect())
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    fn circuit(src: &str) -> (Netlist, LifeCircuit) {
        let n = Netlist::parse(src).unwrap();
        let c = compile(&n).unwrap();
        (n, c)
    }

    /// Inputs fed by injected gliders compute what the guns compute, and
    /// they can change while the circuit runs.
    #[test]
    fn injected_inputs_match_guns() {
        let (n, c) = circuit("input a b\no = and a (not b)\np = xor a b\noutput o p\n");
        let inj = c.injections();
        assert!(inj.len() >= 2, "every input use has a gun");
        assert!(inj.iter().all(|i| i.cells.len() == 5));
        let mut live = LiveRun::new(&c);
        // Change the inputs from one sample to the next, without reloading.
        for bits in [[false, false], [true, false], [true, true], [false, true], [true, false], [false, false]] {
            let got = live.sample(&bits, c.settle, 60);
            assert_eq!(got, c.run(&bits), "{bits:?}");
            assert_eq!(got, n.eval(&bits).unwrap(), "{bits:?}");
        }
    }
}
