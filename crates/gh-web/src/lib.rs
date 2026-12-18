//! WebAssembly bindings for the browser front end (`web/`).
//!
//! The same compiler code as the CLI: a netlist is parsed, compiled to a Life
//! circuit, and simulated here; JavaScript only draws pixels and handles input.

use gh_life::{compile, Grid, LifeCircuit};
use gh_netlist::Netlist;
use wasm_bindgen::prelude::*;

/// Generations a probe stays "on" after a glider passed through it.
const HOLD: u64 = 60;

#[wasm_bindgen]
pub struct Session {
    netlist: Netlist,
    circuit: LifeCircuit,
    inputs: Vec<bool>,
    grid: Grid,
    last_seen: Vec<Option<u64>>,
}

fn bits_to_string(b: &[bool]) -> String {
    b.iter().map(|&x| if x { '1' } else { '0' }).collect()
}

#[wasm_bindgen]
impl Session {
    /// Compile a Lisp program (detected by a leading `(`) or a netlist. All
    /// inputs start at 1.
    #[wasm_bindgen(constructor)]
    pub fn new(src: &str) -> Result<Session, JsError> {
        let netlist = if gh_syntax::looks_like_lisp(src) {
            let p = gh_syntax::load("program.lisp", src).map_err(|d| JsError::new(&d.render(false)))?;
            p.to_netlist(gh_syntax::circuit::FUEL).map_err(|d| JsError::new(&d.render(false)))?
        } else {
            Netlist::parse(src).map_err(|e| JsError::new(&e.to_string()))?
        };
        let circuit = compile(&netlist).map_err(|e| JsError::new(&e.to_string()))?;
        let inputs = vec![true; netlist.inputs.len()];
        let grid = circuit.grid(&inputs);
        let last_seen = vec![None; circuit.probes.len()];
        Ok(Session { netlist, circuit, inputs, grid, last_seen })
    }

    pub fn input_names(&self) -> Vec<String> {
        self.netlist.inputs.clone()
    }

    pub fn output_names(&self) -> Vec<String> {
        self.netlist.outputs.clone()
    }

    pub fn inputs(&self) -> String {
        bits_to_string(&self.inputs)
    }

    /// Set the input values (a string of 0/1) and restart the simulation.
    pub fn set_inputs(&mut self, bits: &str) -> Result<(), JsError> {
        let b: Vec<bool> = bits.chars().filter(|c| *c == '0' || *c == '1').map(|c| c == '1').collect();
        if b.len() != self.inputs.len() {
            return Err(JsError::new(&format!("expected {} input bits", self.inputs.len())));
        }
        self.inputs = b;
        self.reset();
        Ok(())
    }

    pub fn reset(&mut self) {
        self.grid = self.circuit.grid(&self.inputs);
        self.last_seen = vec![None; self.circuit.probes.len()];
    }

    /// Advance `n` generations.
    pub fn step(&mut self, n: u32) {
        for _ in 0..n {
            self.grid.step();
            let t = self.grid.generation;
            for (i, p) in self.circuit.probes.iter().enumerate() {
                if self.grid.count_in(p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1) > 0 {
                    self.last_seen[i] = Some(t);
                }
            }
        }
    }

    pub fn generation(&self) -> f64 {
        self.grid.generation as f64
    }

    pub fn population(&self) -> f64 {
        self.grid.population() as f64
    }

    /// Generation from which the outputs are guaranteed valid.
    pub fn settle(&self) -> f64 {
        self.circuit.settle as f64
    }

    pub fn is_settled(&self) -> bool {
        self.grid.generation >= self.circuit.settle + HOLD
    }

    /// Outputs as currently seen by the probes ('1' = a glider passed recently).
    pub fn outputs(&self) -> String {
        let t = self.grid.generation;
        self.last_seen.iter().map(|s| if s.is_some_and(|s| t - s <= HOLD) { '1' } else { '0' }).collect()
    }

    /// Outputs according to the netlist interpreter.
    pub fn expected(&self) -> String {
        bits_to_string(&self.netlist.eval(&self.inputs).unwrap_or_default())
    }

    /// `[x0, y0, width, height]` of the simulated area, in cells.
    pub fn bounds(&self) -> Vec<i32> {
        vec![self.grid.x0 as i32, self.grid.y0 as i32, self.grid.width as i32, self.grid.height as i32]
    }

    /// Probe boxes, flattened `[x0, y0, x1, y1, ...]`, one per output.
    pub fn probe_rects(&self) -> Vec<i32> {
        self.circuit.probes.iter().flat_map(|p| [p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1]).map(|v| v as i32).collect()
    }

    /// Statistics line for the UI.
    pub fn describe(&self) -> String {
        let r = self.circuit.bbox();
        format!(
            "{} gadgets, {}×{} cells, outputs valid after generation {}",
            self.circuit.parts.len(),
            r.x1 - r.x0 + 1,
            r.y1 - r.y0 + 1,
            self.circuit.settle
        )
    }

    /// The initial pattern for the current inputs, as RLE.
    pub fn rle(&self) -> String {
        self.circuit.to_rle(&self.inputs)
    }

    /// Render a `w`×`h` RGBA image of the cells starting at (`vx`, `vy`), with
    /// `cpp` cells per pixel (below 1 = zoomed in). A pixel is lit if any cell
    /// it covers is alive.
    pub fn render(&self, vx: f64, vy: f64, cpp: f64, w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0u8; (w * h * 4) as usize];
        let span = cpp.max(1.0).ceil() as i64;
        for py in 0..h {
            let cy = (vy + py as f64 * cpp).floor() as i64;
            for px in 0..w {
                let cx = (vx + px as f64 * cpp).floor() as i64;
                let mut alive = false;
                'cell: for dy in 0..span {
                    for dx in 0..span {
                        if self.grid.get(cx + dx, cy + dy) {
                            alive = true;
                            break 'cell;
                        }
                    }
                }
                let i = ((py * w + px) * 4) as usize;
                let inside = self.grid.contains(cx, cy);
                let (r, g, b) = match (alive, inside) {
                    (true, _) => (0xf2, 0xd0, 0x6b),
                    (false, true) => (0x16, 0x1b, 0x22),
                    (false, false) => (0x0d, 0x10, 0x14),
                };
                out[i..i + 4].copy_from_slice(&[r, g, b, 0xff]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_reads_outputs_like_the_interpreter() {
        let mut s = Session::new("input a b\nx = and a b\ny = or a b\noutput x y").unwrap();
        for bits in ["00", "01", "10", "11"] {
            s.set_inputs(bits).unwrap();
            s.step(s.settle() as u32 + 61);
            assert!(s.is_settled());
            assert_eq!(s.outputs(), s.expected(), "inputs {bits}");
        }
    }

    #[test]
    fn compiles_lisp_too() {
        let src = "(defun main (a b) (declare (outputs x)) (if a (not b) b))";
        let mut s = Session::new(src).unwrap();
        assert_eq!(s.output_names(), ["x"]);
        for bits in ["00", "01", "10", "11"] {
            s.set_inputs(bits).unwrap();
            s.step(s.settle() as u32 + 61);
            assert_eq!(s.outputs(), s.expected(), "inputs {bits}");
        }
        // (Error paths build JS objects, so they are only reachable in wasm; the
        // underlying error is checked here.)
        let p = gh_syntax::load("t", "(defun main (a) (+ a 1))").unwrap();
        assert!(p.to_netlist(1000).is_err());
    }

    #[test]
    fn render_has_requested_size() {
        let s = Session::new("input a\nx = not a\noutput x").unwrap();
        assert_eq!(s.render(0.0, 0.0, 2.5, 30, 20).len(), 30 * 20 * 4);
    }
}
