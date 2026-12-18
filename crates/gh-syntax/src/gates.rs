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

//! Logic gates built while evaluating a program symbolically.
//!
//! When a program is compiled to a circuit, `main`'s parameters are unknown
//! bits ("wires"). Gate operations on wires create nodes here instead of
//! computing a value. Nodes are hash-consed (equal gates are shared) and
//! simplified on the fly (`x and t = x`, `x xor x = nil`, ...).

use std::collections::HashMap;

pub type WireId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gate {
    Input(u32),
    Not(WireId),
    And(WireId, WireId),
    Or(WireId, WireId),
    Xor(WireId, WireId),
}

/// A bit: known at compile time, or computed by the circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bit {
    Const(bool),
    Wire(WireId),
}

#[derive(Debug, Default, Clone)]
pub struct Gates {
    pub nodes: Vec<Gate>,
    index: HashMap<Gate, WireId>,
    /// For each node, the function that first created it (index into `functions`).
    pub origin: Vec<Option<u32>>,
    /// For each node, every function on the call chain when it was created.
    pub within: Vec<Vec<u32>>,
    pub functions: Vec<String>,
    /// Calls in progress, innermost last (mirrors the interpreter's calls).
    /// A tail call adds its function to the caller's entry instead of a new
    /// one: the caller's result is the callee's result.
    chain: Vec<Call>,
}

#[derive(Debug, Default, Clone)]
struct Call {
    /// Every function in this run of tail calls.
    functions: Vec<u32>,
    /// The one running now.
    innermost: Option<u32>,
}

impl Gates {
    fn intern(&mut self, name: &str) -> u32 {
        match self.functions.iter().position(|f| f == name) {
            Some(i) => i as u32,
            None => {
                self.functions.push(name.to_string());
                self.functions.len() as u32 - 1
            }
        }
    }

    /// A call to function `f` starts; a tail call replaces the innermost call.
    pub fn enter_function(&mut self, f: Option<&str>, tail: bool) {
        let id = f.map(|n| self.intern(n));
        match self.chain.last_mut() {
            Some(top) if tail => {
                if let Some(i) = id.filter(|i| !top.functions.contains(i)) {
                    top.functions.push(i);
                }
                top.innermost = id;
            }
            _ => self.chain.push(Call { functions: id.into_iter().collect(), innermost: id }),
        }
    }

    /// The innermost call returned.
    pub fn leave_function(&mut self) {
        self.chain.pop();
    }

    /// The function that created a node, if known.
    pub fn function_of(&self, w: WireId) -> Option<&str> {
        self.origin[w as usize].map(|i| self.functions[i as usize].as_str())
    }

    /// Every function that was being called when a node was created.
    pub fn functions_within(&self, w: WireId) -> Vec<&str> {
        self.within[w as usize].iter().map(|&i| self.functions[i as usize].as_str()).collect()
    }

    fn node(&mut self, g: Gate) -> Bit {
        let g = match g {
            Gate::And(a, b) => Gate::And(a.min(b), a.max(b)),
            Gate::Or(a, b) => Gate::Or(a.min(b), a.max(b)),
            Gate::Xor(a, b) => Gate::Xor(a.min(b), a.max(b)),
            g => g,
        };
        if let Some(&id) = self.index.get(&g) {
            return Bit::Wire(id);
        }
        let id = self.nodes.len() as WireId;
        self.nodes.push(g);
        self.origin.push(self.chain.last().and_then(|c| c.innermost));
        let mut within: Vec<u32> = self.chain.iter().flat_map(|c| c.functions.iter().copied()).collect();
        within.sort_unstable();
        within.dedup();
        self.within.push(within);
        self.index.insert(g, id);
        Bit::Wire(id)
    }

    pub fn input(&mut self, i: u32) -> Bit {
        self.node(Gate::Input(i))
    }

    /// Are `a` and `b` complements of each other?
    fn complementary(&self, a: WireId, b: WireId) -> bool {
        self.nodes[a as usize] == Gate::Not(b) || self.nodes[b as usize] == Gate::Not(a)
    }

    pub fn not(&mut self, a: Bit) -> Bit {
        match a {
            Bit::Const(c) => Bit::Const(!c),
            Bit::Wire(w) => match self.nodes[w as usize] {
                Gate::Not(x) => Bit::Wire(x),
                _ => self.node(Gate::Not(w)),
            },
        }
    }

    pub fn and(&mut self, a: Bit, b: Bit) -> Bit {
        match (a, b) {
            (Bit::Const(false), _) | (_, Bit::Const(false)) => Bit::Const(false),
            (Bit::Const(true), x) | (x, Bit::Const(true)) => x,
            (Bit::Wire(x), Bit::Wire(y)) if x == y => a,
            (Bit::Wire(x), Bit::Wire(y)) if self.complementary(x, y) => Bit::Const(false),
            (Bit::Wire(x), Bit::Wire(y)) => self.node(Gate::And(x, y)),
        }
    }

    pub fn or(&mut self, a: Bit, b: Bit) -> Bit {
        match (a, b) {
            (Bit::Const(true), _) | (_, Bit::Const(true)) => Bit::Const(true),
            (Bit::Const(false), x) | (x, Bit::Const(false)) => x,
            (Bit::Wire(x), Bit::Wire(y)) if x == y => a,
            (Bit::Wire(x), Bit::Wire(y)) if self.complementary(x, y) => Bit::Const(true),
            (Bit::Wire(x), Bit::Wire(y)) => self.node(Gate::Or(x, y)),
        }
    }

    pub fn xor(&mut self, a: Bit, b: Bit) -> Bit {
        match (a, b) {
            (Bit::Const(c), x) | (x, Bit::Const(c)) => if c { self.not(x) } else { x },
            (Bit::Wire(x), Bit::Wire(y)) if x == y => Bit::Const(false),
            (Bit::Wire(x), Bit::Wire(y)) if self.complementary(x, y) => Bit::Const(true),
            (Bit::Wire(x), Bit::Wire(y)) => self.node(Gate::Xor(x, y)),
        }
    }

    /// `if c then t else e`, for a condition only known at run time.
    pub fn mux(&mut self, c: Bit, t: Bit, e: Bit) -> Bit {
        match (c, t, e) {
            (Bit::Const(c), _, _) => if c { t } else { e },
            _ if t == e => t,
            (_, Bit::Const(true), Bit::Const(false)) => c,
            (_, Bit::Const(false), Bit::Const(true)) => self.not(c),
            (_, Bit::Const(false), _) => {
                let nc = self.not(c);
                self.and(nc, e)
            }
            (_, Bit::Const(true), _) => self.or(c, e),
            (_, _, Bit::Const(false)) => self.and(c, t),
            (_, _, Bit::Const(true)) => {
                let nc = self.not(c);
                self.or(nc, t)
            }
            _ if t == c => self.or(c, e),
            _ if e == c => self.and(c, t),
            _ => {
                let ct = self.and(c, t);
                let nc = self.not(c);
                let ce = self.and(nc, e);
                self.or(ct, ce)
            }
        }
    }

    /// Value of a bit for concrete input values (for tests).
    pub fn eval(&self, b: Bit, inputs: &[bool]) -> bool {
        let mut vals: Vec<bool> = Vec::with_capacity(self.nodes.len());
        for g in &self.nodes {
            let v = match *g {
                Gate::Input(i) => inputs[i as usize],
                Gate::Not(a) => !vals[a as usize],
                Gate::And(a, b) => vals[a as usize] && vals[b as usize],
                Gate::Or(a, b) => vals[a as usize] || vals[b as usize],
                Gate::Xor(a, b) => vals[a as usize] ^ vals[b as usize],
            };
            vals.push(v);
        }
        match b {
            Bit::Const(c) => c,
            Bit::Wire(w) => vals[w as usize],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplifies_and_shares() {
        let mut g = Gates::default();
        let (a, b) = (g.input(0), g.input(1));
        let x = g.and(a, b);
        assert_eq!(g.and(b, a), x);
        let na = g.not(a);
        assert_eq!(g.not(na), a);
        assert_eq!(g.and(a, na), Bit::Const(false));
        assert_eq!(g.xor(a, a), Bit::Const(false));
        assert_eq!(g.mux(a, Bit::Const(true), Bit::Const(false)), a);
        assert_eq!(g.or(a, Bit::Const(false)), a);
    }

    #[test]
    fn mux_is_correct_for_every_shape() {
        let mut g = Gates::default();
        let ins = [g.input(0), g.input(1), g.input(2)];
        let opts = [ins[0], ins[1], ins[2], Bit::Const(false), Bit::Const(true)];
        for &t in &opts {
            for &e in &opts {
                let m = g.mux(ins[0], t, e);
                for v in 0..8u8 {
                    let iv = [v & 1 != 0, v & 2 != 0, v & 4 != 0];
                    let want = if iv[0] { g.eval(t, &iv) } else { g.eval(e, &iv) };
                    assert_eq!(g.eval(m, &iv), want);
                }
            }
        }
    }
}
