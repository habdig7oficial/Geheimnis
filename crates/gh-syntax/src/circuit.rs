//! Lisp → netlist: elaborate a program into a combinational circuit.
//!
//! `main`'s parameters become circuit inputs (wires). The program runs at
//! compile time: recursion, lists and arithmetic on known values are
//! evaluated away, while logic on wires builds gates. `main` must return a bit
//! (T, NIL or a wire) or a list of bits; those are the circuit outputs, named
//! by `(declare (outputs ...))` or `out` / `out0 out1 ...`.

use crate::ast::*;
use crate::diag::{Diagnostic, Diagnostics};
use crate::eval::{Machine, Value};
use crate::gates::{Bit, Gate};
use gh_netlist::{Netlist, Op, Operand};
use std::collections::{HashMap, HashSet};

/// Default fuel for elaboration.
pub const FUEL: u64 = 100_000_000;

/// Netlist signal name for a Lisp symbol: letters, digits and `_`.
fn signal_name(s: &str) -> String {
    let mut out: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

impl Program {
    /// Compile to a netlist (see the module documentation).
    pub fn to_netlist(&self, fuel: u64) -> Result<Netlist, Diagnostics> {
        let wrap = |d: Diagnostic| Diagnostics { file: self.file.clone(), list: vec![d] };
        let main = self.get("main").ok_or_else(|| wrap(Diagnostic::new(0..0, "no `main` definition")))?;
        let params: &[Ident] = match &main.value.kind {
            ExprKind::Lambda(ps, _) => ps,
            _ => &[],
        };

        let mut m = Machine::new(self, fuel);
        let inputs: Vec<Value> = (0..params.len()).map(|i| Value::from_bit(m.gates.input(i as u32))).collect();
        let f = m.eval(&main.value).map_err(wrap)?;
        let result = m.apply(f, inputs, &main.name.span).map_err(wrap)?;

        let bad = |v: &Value| {
            wrap(
                Diagnostic::new(main.name.span.clone(), format!("`main` must return a bit or a list of bits, got {v}"))
                    .with_note("bits are T, NIL, or values computed from the inputs with logic gates"),
            )
        };
        let outs: Vec<Bit> = match result.as_bit() {
            Some(b) => vec![b],
            None => {
                let items = result.to_vec().ok_or_else(|| bad(&result))?;
                items.iter().map(|v| v.as_bit().ok_or_else(|| bad(&result))).collect::<Result<_, _>>()?
            }
        };

        // Names: inputs from the parameters, outputs from the declaration.
        let input_names: Vec<String> = params.iter().map(|p| signal_name(&p.name)).collect();
        let output_names: Vec<String> = match main.decl("outputs") {
            Some(d) => {
                let names: Vec<String> = d.args.iter().map(|a| signal_name(&a.to_string())).collect();
                if names.len() != outs.len() {
                    return Err(wrap(Diagnostic::new(
                        d.span.clone(),
                        format!("{} output name(s) declared, but `main` returns {} bit(s)", names.len(), outs.len()),
                    )));
                }
                names
            }
            None if outs.len() == 1 => vec!["out".into()],
            None => (0..outs.len()).map(|i| format!("out{i}")).collect(),
        };
        let mut taken: HashSet<String> = HashSet::new();
        for n in input_names.iter().chain(&output_names) {
            if !taken.insert(n.clone()) {
                let span = main.decl("outputs").map_or(main.name.span.clone(), |d| d.span.clone());
                return Err(wrap(Diagnostic::new(span, format!("signal name `{n}` is used twice (inputs and outputs need distinct names)"))));
            }
        }

        // Gates reachable from the outputs.
        let nodes = &m.gates.nodes;
        let mut live = vec![false; nodes.len()];
        let mut todo: Vec<u32> = outs.iter().filter_map(|b| if let Bit::Wire(w) = b { Some(*w) } else { None }).collect();
        while let Some(w) = todo.pop() {
            if std::mem::replace(&mut live[w as usize], true) {
                continue;
            }
            match nodes[w as usize] {
                Gate::Input(_) => {}
                Gate::Not(a) => todo.push(a),
                Gate::And(a, b) | Gate::Or(a, b) | Gate::Xor(a, b) => todo.extend([a, b]),
            }
        }

        // Name each live gate: an output's name if it is that output's gate, else n<k>.
        let mut names: HashMap<u32, String> = HashMap::new();
        for (w, gate) in nodes.iter().enumerate() {
            if let Gate::Input(i) = gate {
                names.insert(w as u32, input_names[*i as usize].clone());
            }
        }
        let mut output_defs = Vec::new();
        for (name, b) in output_names.iter().zip(&outs) {
            match b {
                Bit::Wire(w) if !names.contains_key(w) => {
                    names.insert(*w, name.clone());
                }
                _ => output_defs.push((name.clone(), *b)),
            }
        }
        let mut k = 0;
        for w in 0..nodes.len() as u32 {
            if live[w as usize] && !names.contains_key(&w) {
                let name = loop {
                    k += 1;
                    let n = format!("n{k}");
                    if taken.insert(n.clone()) {
                        break n;
                    }
                };
                names.insert(w, name);
            }
        }

        let sig = |w: u32| Operand::Signal(names[&w].clone());
        let operand = |b: Bit| match b {
            Bit::Const(c) => Operand::Const(c),
            Bit::Wire(w) => sig(w),
        };
        let mut defs = Vec::new();
        for (w, gate) in nodes.iter().enumerate() {
            if !live[w] {
                continue;
            }
            let e = match *gate {
                Gate::Input(_) => continue,
                Gate::Not(a) => Operand::Expr(Op::Not, vec![sig(a)]),
                Gate::And(a, b) => Operand::Expr(Op::And, vec![sig(a), sig(b)]),
                Gate::Or(a, b) => Operand::Expr(Op::Or, vec![sig(a), sig(b)]),
                Gate::Xor(a, b) => Operand::Expr(Op::Xor, vec![sig(a), sig(b)]),
            };
            defs.push((names[&(w as u32)].clone(), e));
        }
        for (name, b) in output_defs {
            defs.push((name, Operand::Expr(Op::Buf, vec![operand(b)])));
        }
        Ok(Netlist { inputs: input_names, outputs: output_names, defs })
    }
}

/// The `Lisp → netlist` pass.
pub struct LispToNetlist {
    pub fuel: u64,
}

impl Default for LispToNetlist {
    fn default() -> Self {
        LispToNetlist { fuel: FUEL }
    }
}

impl gh_pass::Pass for LispToNetlist {
    type In = Program;
    type Out = Netlist;

    fn name(&self) -> &'static str {
        "lisp-to-netlist"
    }

    fn run(&self, p: Program, _: &mut gh_pass::Ctx) -> gh_pass::Result<Netlist> {
        Ok(p.to_netlist(self.fuel)?)
    }
}
