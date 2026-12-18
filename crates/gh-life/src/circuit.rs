//! A compiled Life circuit and the netlist -> Life pass.

use crate::cells::Cells;
use crate::grid::Grid;
use crate::synth::{build, eater_for_output, part_cells, Dir, Part, Rect, Wire};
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

/// Compile a netlist into a Life circuit.
pub fn compile(n: &Netlist) -> Result<LifeCircuit> {
    let exprs = n.to_exprs()?;
    let mut parts = vec![];
    let mut probes = vec![];
    let mut wires = vec![];
    let mut next_x = 0i64;
    let mut max_y = 0i64;
    for (name, e) in n.outputs.iter().zip(&exprs) {
        let built = build(e, Dir::SE);
        // Place each output's circuit to the right of the previous one, tops aligned.
        let (probe_rect, mut placed_parts, rect) = match built {
            Some(b) => {
                let b = b.translate_to(next_x, 0);
                let (probe, eater, eater_rect) = eater_for_output(&b);
                wires.extend(b.wires.iter().cloned());
                let mut ps = b.parts.clone();
                ps.push(eater);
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
        next_x = rect.x1 + 120;
        max_y = max_y.max(rect.y1);
    }
    if parts.is_empty() && n.outputs.is_empty() {
        return Err(Error::new("life", "the netlist has no outputs"));
    }
    // Every stream moves down one cell per 4 generations; add start-up slack.
    let settle = 4 * (max_y.max(0) as u64 + 100) + 300;
    Ok(LifeCircuit { inputs: n.inputs.clone(), outputs: n.outputs.clone(), parts, probes, wires, settle })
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
