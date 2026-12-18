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

//! Infinite Rule 110 initial conditions: `...LLL C RRR...`.
//!
//! Cook's construction is not finite: the left side repeats one block forever
//! and so does the right side. A [`Pattern`] stores one period of each side and
//! the finite centre. A [`Universe`] lays out enough copies so that a chosen
//! window stays exact for a chosen number of generations.

use crate::automaton::{bits_from_str, bits_to_str, Row};
use gh_pass::{Error, Ir, Observation, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// One period of the left side (repeated infinitely to the left).
    pub left: Vec<bool>,
    /// Finite centre.
    pub center: Vec<bool>,
    /// One period of the right side (repeated infinitely to the right).
    pub right: Vec<bool>,
}

impl Pattern {
    /// Text form: three lines `left: <bits>`, `center: <bits>`, `right: <bits>`.
    pub fn to_text(&self) -> String {
        format!(
            "# Rule 110 initial condition: ...(left)* center (right)*...\nleft: {}\ncenter: {}\nright: {}\n",
            bits_to_str(&self.left),
            bits_to_str(&self.center),
            bits_to_str(&self.right)
        )
    }

    pub fn from_text(src: &str) -> Result<Self> {
        let mut p = Pattern { left: vec![], center: vec![], right: vec![] };
        for line in src.lines() {
            let line = line.split('#').next().unwrap().trim();
            if let Some((k, v)) = line.split_once(':') {
                let bits = bits_from_str(v);
                match k.trim() {
                    "left" => p.left = bits,
                    "center" => p.center = bits,
                    "right" => p.right = bits,
                    k => return Err(Error::new("rule110", format!("unknown key {k:?}"))),
                }
            }
        }
        p.check()?;
        Ok(p)
    }

    fn check(&self) -> Result<()> {
        if self.left.is_empty() || self.right.is_empty() {
            return Err(Error::new("rule110", "left and right periods must be non-empty"));
        }
        Ok(())
    }

    /// Lay out the pattern with the given number of left/right period copies.
    /// Returns the row and the index where the centre starts.
    pub fn layout(&self, left_copies: usize, right_copies: usize) -> (Vec<bool>, usize) {
        let mut v = Vec::with_capacity(
            self.left.len() * left_copies + self.center.len() + self.right.len() * right_copies,
        );
        for _ in 0..left_copies {
            v.extend_from_slice(&self.left);
        }
        let origin = v.len();
        v.extend_from_slice(&self.center);
        for _ in 0..right_copies {
            v.extend_from_slice(&self.right);
        }
        (v, origin)
    }

    /// Golly-compatible RLE (rule `W110`) of a finite window of the layout.
    pub fn to_rle(&self, left_copies: usize, right_copies: usize) -> String {
        let (bits, _) = self.layout(left_copies, right_copies);
        let mut out = format!("x = {}, y = 1, rule = W110\n", bits.len());
        let mut line = String::new();
        let mut i = 0;
        while i < bits.len() {
            let b = bits[i];
            let mut j = i;
            while j < bits.len() && bits[j] == b {
                j += 1;
            }
            let n = j - i;
            let tag = if b { 'o' } else { 'b' };
            let item = if n > 1 { format!("{n}{tag}") } else { tag.to_string() };
            if line.len() + item.len() > 70 {
                out.push_str(&line);
                out.push('\n');
                line.clear();
            }
            line.push_str(&item);
            i = j;
        }
        line.push('!');
        out.push_str(&line);
        out.push('\n');
        out
    }
}

/// A finite simulation of an infinite [`Pattern`] that is exact, for every
/// generation up to `max_gens`, on cells `[origin - view_left, origin + center + view_right)`.
pub struct Universe {
    row: Row,
    scratch: Row,
    /// Index of the first centre cell in `row`.
    pub origin: usize,
    pub generation: u64,
    max_gens: u64,
    exact_start: usize,
    exact_end: usize,
}

impl Universe {
    pub fn new(p: &Pattern, max_gens: u64, view_left: usize, view_right: usize) -> Self {
        let g = max_gens as usize;
        let lc = (g + view_left).div_ceil(p.left.len()) + 1;
        let rc = (g + view_right).div_ceil(p.right.len()) + 1;
        let (bits, origin) = p.layout(lc, rc);
        Self {
            row: Row::from_bits(&bits),
            scratch: Row::zeros(0),
            origin,
            generation: 0,
            max_gens,
            exact_start: origin - view_left,
            exact_end: origin + p.center.len() + view_right,
        }
    }

    pub fn step(&mut self) {
        assert!(self.generation < self.max_gens, "Universe sized for {} generations", self.max_gens);
        self.row.step_into(&mut self.scratch);
        std::mem::swap(&mut self.row, &mut self.scratch);
        self.generation += 1;
    }

    pub fn run(&mut self, gens: u64) {
        for _ in 0..gens {
            self.step();
        }
    }

    /// The exact window (cell indices relative to `row`).
    pub fn exact_range(&self) -> std::ops::Range<usize> {
        self.exact_start..self.exact_end
    }

    /// Cells relative to the centre origin; `rel` may be negative.
    pub fn cells(&self, rel: std::ops::Range<isize>) -> Vec<bool> {
        let a = (self.origin as isize + rel.start) as usize;
        let b = (self.origin as isize + rel.end) as usize;
        assert!(
            a >= self.exact_start && b <= self.exact_end,
            "requested cells outside the exact window"
        );
        self.row.bits(a..b)
    }

    /// Positions (relative to the centre origin) where `pat` occurs in the exact window.
    pub fn find(&self, pat: &[bool]) -> Vec<isize> {
        self.row
            .find_all(pat, self.exact_range())
            .into_iter()
            .map(|i| i as isize - self.origin as isize)
            .collect()
    }

    pub fn exact_cells(&self) -> Vec<bool> {
        self.row.bits(self.exact_range())
    }
}

impl Ir for Pattern {
    const NAME: &'static str = "rule110";

    fn verify(&self) -> Result<()> {
        self.check()
    }

    fn pretty(&self) -> String {
        self.to_text()
    }

    /// Observation: `[generation]` at which the halting signature appeared, or
    /// empty if it did not appear within `fuel` generations (see [`crate::decode`]).
    fn interpret(&self, input: &[u64], fuel: u64) -> Result<Observation> {
        if !input.is_empty() {
            return Err(Error::new("rule110", "input must be compiled into the pattern"));
        }
        crate::decode::observe(self, fuel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_roundtrip() {
        let p = Pattern { left: bits_from_str("10"), center: bits_from_str("111"), right: bits_from_str("0") };
        assert_eq!(Pattern::from_text(&p.to_text()).unwrap(), p);
    }

    #[test]
    fn rle_runs() {
        let p = Pattern { left: bits_from_str("1100"), center: vec![], right: bits_from_str("1") };
        assert_eq!(p.to_rle(1, 2), "x = 6, y = 1, rule = W110\n2o2b2o!\n");
    }

    #[test]
    fn exact_window_matches_bigger_universe() {
        let e = bits_from_str("11111000100110");
        let p = Pattern { left: e.clone(), center: bits_from_str("111110"), right: e };
        let mut small = Universe::new(&p, 40, 30, 30);
        let mut big = Universe::new(&p, 200, 300, 300);
        small.run(40);
        big.run(40);
        assert_eq!(small.cells(-30..36), big.cells(-30..36));
    }
}
