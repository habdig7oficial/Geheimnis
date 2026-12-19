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

//! Netlist IR: combinational logic circuits.
//!
//! Text syntax, one statement per line (`#` starts a comment):
//! ```text
//! input a b cin
//! t = xor a b
//! sum = xor t cin
//! cout = or (and a b) (and t cin)
//! output sum cout
//! ```
//! Operators: `and or xor nand nor xnor` (2 or more operands), `not buf`
//! (1 operand). Operands are signal names, `0`/`1`, or parenthesised
//! sub-expressions. Every signal is defined once; cycles are rejected.
//!
//! Registers (sequential logic) are not part of this IR yet.
//!
//! A netlist elaborated from Lisp also carries comment lines starting `#@`
//! that say which `defun` built each signal; see [`Annotated`].

use gh_pass::{Error, Ir, Observation, Result};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Xnor,
    Not,
    Buf,
}

impl Op {
    fn parse(s: &str) -> Option<Op> {
        Some(match s {
            "and" => Op::And,
            "or" => Op::Or,
            "xor" => Op::Xor,
            "nand" => Op::Nand,
            "nor" => Op::Nor,
            "xnor" => Op::Xnor,
            "not" => Op::Not,
            "buf" => Op::Buf,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Op::And => "and",
            Op::Or => "or",
            Op::Xor => "xor",
            Op::Nand => "nand",
            Op::Nor => "nor",
            Op::Xnor => "xnor",
            Op::Not => "not",
            Op::Buf => "buf",
        }
    }

    fn unary(self) -> bool {
        matches!(self, Op::Not | Op::Buf)
    }

    pub fn eval(self, args: &[bool]) -> bool {
        let and = args.iter().all(|&b| b);
        let or = args.iter().any(|&b| b);
        let xor = args.iter().fold(false, |a, &b| a ^ b);
        match self {
            Op::And => and,
            Op::Or => or,
            Op::Xor => xor,
            Op::Nand => !and,
            Op::Nor => !or,
            Op::Xnor => !xor,
            Op::Not => !args[0],
            Op::Buf => args[0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    Signal(String),
    Const(bool),
    Expr(Op, Vec<Operand>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Netlist {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    /// Signal definitions in source order.
    pub defs: Vec<(String, Operand)>,
}

/// Boolean expression tree over the circuit inputs (the netlist with every
/// signal inlined). Shared sub-trees are `Rc`s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Input(usize),
    Const(bool),
    Not(Rc<Expr>),
    And(Rc<Expr>, Rc<Expr>),
    Or(Rc<Expr>, Rc<Expr>),
    Xor(Rc<Expr>, Rc<Expr>),
}

impl Expr {
    pub fn eval(&self, inputs: &[bool]) -> bool {
        match self {
            Expr::Input(i) => inputs[*i],
            Expr::Const(b) => *b,
            Expr::Not(a) => !a.eval(inputs),
            Expr::And(a, b) => a.eval(inputs) && b.eval(inputs),
            Expr::Or(a, b) => a.eval(inputs) || b.eval(inputs),
            Expr::Xor(a, b) => a.eval(inputs) ^ b.eval(inputs),
        }
    }
}

fn err(msg: impl Into<String>) -> Error {
    Error::new("netlist", msg)
}

fn tokenize(s: &str) -> Vec<String> {
    let mut toks = vec![];
    let mut cur = String::new();
    for c in s.chars() {
        if c == '(' || c == ')' || c.is_whitespace() || c == ',' {
            if !cur.is_empty() {
                toks.push(std::mem::take(&mut cur));
            }
            if c == '(' || c == ')' {
                toks.push(c.to_string());
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    toks
}

/// Parse `op a b ...` or a single operand from `toks[*i..]`.
fn parse_expr(toks: &[String], i: &mut usize, top: bool) -> Result<Operand> {
    let t = toks.get(*i).ok_or_else(|| err("unexpected end of expression"))?;
    if t == "(" {
        *i += 1;
        let e = parse_expr(toks, i, true)?;
        if toks.get(*i).map(String::as_str) != Some(")") {
            return Err(err("missing `)`"));
        }
        *i += 1;
        return Ok(e);
    }
    if let Some(op) = Op::parse(t) {
        if !top {
            return Err(err(format!("put `{t} ...` in parentheses when it is an operand")));
        }
        *i += 1;
        let mut args = vec![];
        while *i < toks.len() && toks[*i] != ")" {
            args.push(parse_expr(toks, i, false)?);
        }
        let ok = if op.unary() { args.len() == 1 } else { args.len() >= 2 };
        if !ok {
            return Err(err(format!("`{}` takes {} operand(s), got {}", op.name(), if op.unary() { "1" } else { "2+" }, args.len())));
        }
        return Ok(Operand::Expr(op, args));
    }
    *i += 1;
    Ok(match t.as_str() {
        "0" => Operand::Const(false),
        "1" => Operand::Const(true),
        name if name.chars().all(|c| c.is_alphanumeric() || c == '_') => Operand::Signal(name.to_string()),
        other => return Err(err(format!("bad operand {other:?}"))),
    })
}

impl Netlist {
    pub fn parse(src: &str) -> Result<Netlist> {
        let mut n = Netlist { inputs: vec![], outputs: vec![], defs: vec![] };
        for (lineno, line) in src.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let at = |e: Error| err(format!("line {}: {}", lineno + 1, e.message));
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[0] {
                "input" => n.inputs.extend(words[1..].iter().map(|s| s.to_string())),
                "output" => n.outputs.extend(words[1..].iter().map(|s| s.to_string())),
                _ => {
                    let (lhs, rhs) = line.split_once('=').ok_or_else(|| at(err("expected `name = expression`")))?;
                    let toks = tokenize(rhs);
                    let mut i = 0;
                    let e = parse_expr(&toks, &mut i, true).map_err(at)?;
                    if i != toks.len() {
                        return Err(at(err(format!("unexpected {:?}", toks[i]))));
                    }
                    n.defs.push((lhs.trim().to_string(), e));
                }
            }
        }
        n.verify()?;
        Ok(n)
    }

    /// Inline everything into one expression per output.
    pub fn to_exprs(&self) -> Result<Vec<Rc<Expr>>> {
        Ok(self.signal_exprs()?.0)
    }

    /// Like [`Netlist::to_exprs`], also returning the expression of every
    /// signal. Expressions are shared: a signal used twice is the same `Rc`,
    /// so `Rc::as_ptr` identifies the signal a sub-expression came from.
    pub fn signal_exprs(&self) -> Result<(Vec<Rc<Expr>>, HashMap<String, Rc<Expr>>)> {
        self.verify()?;
        let defs: HashMap<&str, &Operand> = self.defs.iter().map(|(n, e)| (n.as_str(), e)).collect();
        let mut memo: HashMap<String, Rc<Expr>> = HashMap::new();
        fn lower(
            o: &Operand,
            n: &Netlist,
            defs: &HashMap<&str, &Operand>,
            memo: &mut HashMap<String, Rc<Expr>>,
        ) -> Rc<Expr> {
            match o {
                Operand::Const(b) => Rc::new(Expr::Const(*b)),
                Operand::Signal(s) => {
                    if let Some(e) = memo.get(s) {
                        return e.clone();
                    }
                    let e = match n.inputs.iter().position(|i| i == s) {
                        Some(i) => Rc::new(Expr::Input(i)),
                        None => lower(defs[s.as_str()], n, defs, memo),
                    };
                    memo.insert(s.clone(), e.clone());
                    e
                }
                Operand::Expr(op, args) => {
                    let a: Vec<Rc<Expr>> = args.iter().map(|x| lower(x, n, defs, memo)).collect();
                    let fold = |f: fn(Rc<Expr>, Rc<Expr>) -> Expr| {
                        a.iter().skip(1).fold(a[0].clone(), |acc, x| Rc::new(f(acc, x.clone())))
                    };
                    let not = |e: Rc<Expr>| Rc::new(Expr::Not(e));
                    match op {
                        Op::And => fold(Expr::And),
                        Op::Or => fold(Expr::Or),
                        Op::Xor => fold(Expr::Xor),
                        Op::Nand => not(fold(Expr::And)),
                        Op::Nor => not(fold(Expr::Or)),
                        Op::Xnor => not(fold(Expr::Xor)),
                        Op::Not => not(a[0].clone()),
                        Op::Buf => a[0].clone(),
                    }
                }
            }
        }
        for i in &self.inputs {
            lower(&Operand::Signal(i.clone()), self, &defs, &mut memo);
        }
        let outs = self.outputs.iter().map(|o| lower(&Operand::Signal(o.clone()), self, &defs, &mut memo)).collect();
        Ok((outs, memo))
    }

    pub fn eval(&self, inputs: &[bool]) -> Result<Vec<bool>> {
        if inputs.len() != self.inputs.len() {
            return Err(err(format!("expected {} inputs, got {}", self.inputs.len(), inputs.len())));
        }
        Ok(self.to_exprs()?.iter().map(|e| e.eval(inputs)).collect())
    }
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Operand::Signal(s) => write!(f, "{s}"),
            Operand::Const(b) => write!(f, "{}", *b as u8),
            Operand::Expr(op, args) => {
                write!(f, "{}", op.name())?;
                for a in args {
                    match a {
                        Operand::Expr(..) => write!(f, " ({a})")?,
                        _ => write!(f, " {a}")?,
                    }
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for Netlist {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "input {}", self.inputs.join(" "))?;
        for (n, e) in &self.defs {
            writeln!(f, "{n} = {e}")?;
        }
        writeln!(f, "output {}", self.outputs.join(" "))
    }
}

impl Ir for Netlist {
    const NAME: &'static str = "netlist";

    fn verify(&self) -> Result<()> {
        let mut defined: HashSet<&str> = self.inputs.iter().map(String::as_str).collect();
        if defined.len() != self.inputs.len() {
            return Err(err("duplicate input"));
        }
        for (n, _) in &self.defs {
            if !defined.insert(n) {
                return Err(err(format!("signal {n:?} defined twice")));
            }
        }
        fn uses<'a>(o: &'a Operand, out: &mut Vec<&'a str>) {
            match o {
                Operand::Signal(s) => out.push(s),
                Operand::Const(_) => {}
                Operand::Expr(_, args) => args.iter().for_each(|a| uses(a, out)),
            }
        }
        let defs: HashMap<&str, &Operand> = self.defs.iter().map(|(n, e)| (n.as_str(), e)).collect();
        for (n, e) in &self.defs {
            let mut u = vec![];
            uses(e, &mut u);
            if let Some(bad) = u.iter().find(|s| !defined.contains(**s)) {
                return Err(err(format!("{n} uses undefined signal {bad:?}")));
            }
        }
        for o in &self.outputs {
            if !defined.contains(o.as_str()) {
                return Err(err(format!("output {o:?} is not defined")));
            }
        }
        // Cycle check (depth-first search over definitions).
        fn visit<'a>(
            s: &'a str,
            defs: &HashMap<&'a str, &'a Operand>,
            state: &mut HashMap<&'a str, u8>,
        ) -> Result<()> {
            match state.get(s) {
                Some(1) => return Err(err(format!("combinational cycle through {s:?}"))),
                Some(2) => return Ok(()),
                _ => {}
            }
            let Some(e) = defs.get(s) else { return Ok(()) };
            state.insert(s, 1);
            let mut u = vec![];
            uses(e, &mut u);
            for d in u {
                visit(d, defs, state)?;
            }
            state.insert(s, 2);
            Ok(())
        }
        let mut state = HashMap::new();
        for (n, _) in &self.defs {
            visit(n, &defs, &mut state)?;
        }
        Ok(())
    }

    fn pretty(&self) -> String {
        self.to_string()
    }

    /// Input values in order (non-zero = 1); observation = output values.
    fn interpret(&self, input: &[u64], _fuel: u64) -> Result<Observation> {
        let bits: Vec<bool> = input.iter().map(|&x| x != 0).collect();
        Ok(self.eval(&bits)?.into_iter().map(u64::from).collect())
    }
}

/// Label of the circuit inputs in [`Annotated::owner`].
pub const INPUTS: &str = "inputs";

/// A netlist elaborated from a Lisp program, with the annotations the Lisp
/// elaborator (`lisp/elaborate.lisp`) writes as `#@` comment lines:
/// ```text
/// #@ entry main               the function compiled
/// #@ functions main f g       every defun, in source order
/// #@ owner n1 f               the defun whose code built signal n1 (inputs: `inputs`)
/// #@ within n1 f main         every defun running when it was built
/// #@ register ticks 4 0       a machine's register: name, bits, initial value
/// ```
/// Plain netlists parse too, with no annotations.
#[derive(Debug, Clone)]
pub struct Annotated {
    pub netlist: Netlist,
    pub entry: Option<String>,
    pub functions: Vec<String>,
    pub owner: HashMap<String, String>,
    pub within: HashMap<String, Vec<String>>,
    /// A machine's registers (from `defmachine`), in order: empty for a
    /// plain circuit.
    pub registers: Vec<Register>,
}

/// A register of a machine: `width` bits, inputs `<name>0..` and outputs
/// `next_<name>0..`, least significant first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Register {
    pub name: String,
    pub width: usize,
    pub initial: u64,
}

impl Annotated {
    pub fn parse(src: &str) -> Result<Annotated> {
        let netlist = Netlist::parse(src)?;
        let mut a = Annotated {
            netlist,
            entry: None,
            functions: vec![],
            owner: HashMap::new(),
            within: HashMap::new(),
            registers: vec![],
        };
        for line in src.lines() {
            let Some(rest) = line.trim().strip_prefix("#@") else { continue };
            let words: Vec<&str> = rest.split_whitespace().collect();
            match words.as_slice() {
                ["entry", name] => a.entry = Some(name.to_string()),
                ["functions", names @ ..] => a.functions = names.iter().map(|s| s.to_string()).collect(),
                ["owner", signal, f] => {
                    a.owner.insert(signal.to_string(), f.to_string());
                }
                ["within", signal, fs @ ..] => {
                    a.within.insert(signal.to_string(), fs.iter().map(|s| s.to_string()).collect());
                }
                ["register", name, width, initial] => {
                    let (Ok(width), Ok(initial)) = (width.parse(), initial.parse()) else {
                        return Err(err(format!("bad annotation `{}`", line.trim())));
                    };
                    a.registers.push(Register { name: name.to_string(), width, initial });
                }
                _ => return Err(err(format!("bad annotation `{}`", line.trim()))),
            }
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotations() {
        let a = Annotated::parse(
            "#@ entry main\n#@ functions main f\ninput a b\nn1 = and a b\n#@ owner n1 f\n#@ within n1 f main\n#@ owner a inputs\noutput n1\n",
        )
        .unwrap();
        assert_eq!(a.entry.as_deref(), Some("main"));
        assert_eq!(a.functions, ["main", "f"]);
        assert_eq!(a.owner["n1"], "f");
        assert_eq!(a.owner["a"], INPUTS);
        assert_eq!(a.within["n1"], ["f", "main"]);
        assert!(Annotated::parse("input a\n#@ bogus\noutput a\n").is_err());
        assert!(Annotated::parse("input a\noutput a\n").unwrap().functions.is_empty());
        let m = Annotated::parse("#@ register ticks 4 3\ninput ticks0\noutput ticks0\n").unwrap();
        assert_eq!(m.registers, [Register { name: "ticks".into(), width: 4, initial: 3 }]);
    }

    const FULL_ADDER: &str = "input a b cin\nt = xor a b\nsum = xor t cin\ncout = or (and a b) (and t cin)\noutput sum cout\n";

    #[test]
    fn full_adder_truth_table() {
        let n = Netlist::parse(FULL_ADDER).unwrap();
        for i in 0..8u32 {
            let bits: Vec<bool> = (0..3).map(|k| i >> k & 1 == 1).collect();
            let total = bits.iter().filter(|&&b| b).count();
            assert_eq!(n.eval(&bits).unwrap(), vec![total % 2 == 1, total >= 2]);
        }
    }

    #[test]
    fn roundtrip() {
        let n = Netlist::parse(FULL_ADDER).unwrap();
        assert_eq!(Netlist::parse(&n.to_string()).unwrap(), n);
    }

    #[test]
    fn rejects_bad_netlists() {
        assert!(Netlist::parse("input a\nx = and a y\noutput x").is_err());
        assert!(Netlist::parse("input a\nx = and a y\ny = or x a\noutput x").is_err());
        assert!(Netlist::parse("input a\nx = not a a\noutput x").is_err());
        assert!(Netlist::parse("input a\noutput z").is_err());
    }

    #[test]
    fn nary_and_derived_ops() {
        let n = Netlist::parse("input a b c\nx = nand a b c\ny = xnor a b\noutput x y").unwrap();
        assert_eq!(n.eval(&[true, true, true]).unwrap(), vec![false, true]);
        assert_eq!(n.eval(&[true, false, true]).unwrap(), vec![true, false]);
    }
}
