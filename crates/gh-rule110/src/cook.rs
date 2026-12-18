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

//! Matthew Cook's compiler from a cyclic tag system to a Rule 110 initial state.
//!
//! Source: M. Cook, "A Concrete View of Rule 110 Computation", EPTCS 1 (2009)
//! 31-55, arXiv:0906.3248, section 1.4. The twelve blocks of space-time A-L
//! (figures 1 and 2 of the paper) are in `data/cook2009_blocks.txt`.
//!
//! The initial state is built by gluing blocks along their zig-zag seams and
//! following the t = 0 row, which starts in block C:
//!
//! * centre: `C`, then each tape `N` -> `ED`, each `Y` -> `FD`, with the very
//!   last `D` replaced by `G`;
//! * right (periodic): each appendant `Y` -> `II`, `N` -> `IJ`, the first `I`
//!   of an appendant replaced by `KH`, an empty appendant -> `L`; finally the
//!   first `K` of the whole list is moved to the end;
//! * left (periodic): `[A]^v B [A]^13 B [A]^11 B [A]^12 B` with
//!   `v = 76 #Y + 80 #N + 60 #nonempty + 43 #empty`.
//!
//! `Y` is a 1 bit and `N` a 0 bit of the [`Cts`].

use crate::automaton::bits_from_str;
use crate::pattern::Pattern;
use gh_cts::Cts;
use gh_pass::{Ctx, Error, Pass, Result};
use std::collections::HashMap;
use std::sync::OnceLock;

/// One block: rows of cells in time order, each with the column of its first cell.
#[derive(Debug, Clone)]
pub struct Block {
    pub name: char,
    rows: Vec<(i64, Vec<bool>)>,
    /// `None` for block C, which is given over a fixed range of rows.
    period: Option<i64>,
    drift: i64,
}

impl Block {
    fn valid(&self, r: i64) -> bool {
        self.period.is_some() || (0..self.rows.len() as i64).contains(&r)
    }

    /// Column of the first cell and the cells of row `r` (any integer for periodic blocks).
    pub fn row(&self, r: i64) -> (i64, &[bool]) {
        match self.period {
            Some(p) => {
                let (q, s) = (r.div_euclid(p), r.rem_euclid(p));
                let (l, bits) = &self.rows[s as usize];
                (l + q * self.drift, bits)
            }
            None => {
                let (l, bits) = &self.rows[r as usize];
                (*l, bits)
            }
        }
    }

    fn left(&self, r: i64) -> i64 {
        self.row(r).0
    }

    fn right(&self, r: i64) -> i64 {
        let (l, b) = self.row(r);
        l + b.len() as i64
    }

    /// Canonical representative of row `r` (row phase), used to detect periodicity.
    fn phase(&self, r: i64) -> i64 {
        self.period.map_or(r, |p| r.rem_euclid(p))
    }

    fn candidates(&self) -> std::ops::Range<i64> {
        0..self.period.unwrap_or(self.rows.len() as i64)
    }
}

/// The twelve blocks of the construction.
pub struct Blocks {
    blocks: HashMap<char, Block>,
    /// Row of block C that is the initial state (t = 0).
    pub c_t0: i64,
}

/// Rows compared on each side when matching two zig-zag seams (> one period).
const SEAM_WINDOW: i64 = 32;

impl Blocks {
    pub fn standard() -> &'static Blocks {
        static B: OnceLock<Blocks> = OnceLock::new();
        B.get_or_init(|| Blocks::from_text(include_str!("../data/cook2009_blocks.txt")))
    }

    pub fn from_text(src: &str) -> Self {
        let mut blocks = HashMap::new();
        let mut c_t0 = 0;
        let mut cur: Option<Block> = None;
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            if words[0] == "block" {
                if let Some(b) = cur.take() {
                    blocks.insert(b.name, b);
                }
                let name = words[1].chars().next().unwrap();
                let (period, drift) = match words[2] {
                    "t0" => {
                        c_t0 = words[3].parse().unwrap();
                        (None, 0)
                    }
                    "period" => (Some(words[3].parse().unwrap()), words[5].parse().unwrap()),
                    w => panic!("bad block header {w}"),
                };
                cur = Some(Block { name, rows: vec![], period, drift });
            } else {
                let b = cur.as_mut().expect("row before block header");
                b.rows.push((words[0].parse().unwrap(), bits_from_str(words[1])));
            }
        }
        if let Some(b) = cur.take() {
            blocks.insert(b.name, b);
        }
        Blocks { blocks, c_t0 }
    }

    pub fn get(&self, name: char) -> &Block {
        &self.blocks[&name]
    }

    /// Given that row `rx` of `x` is on the t = 0 row, find the row of `y`
    /// (attached on the right of `x`) that continues it: the one where `y`'s
    /// left seam has the same zig-zag phase as `x`'s right seam.
    fn match_seam(x: &Block, rx: i64, y: &Block, y_is_right: bool) -> i64 {
        let (a, b) = if y_is_right { (x, y) } else { (y, x) };
        let mut found = vec![];
        for ry in y.candidates() {
            let (ra, rb) = if y_is_right { (rx, ry) } else { (ry, rx) };
            // `a` is the block on the left, `b` the block on the right.
            let mut offset = None;
            let mut ok = true;
            let mut checked = 0;
            for d in -SEAM_WINDOW..=SEAM_WINDOW {
                if !a.valid(ra + d) || !b.valid(rb + d) {
                    continue;
                }
                let o = a.right(ra + d) - b.left(rb + d);
                checked += 1;
                if *offset.get_or_insert(o) != o {
                    ok = false;
                    break;
                }
            }
            if ok && checked > SEAM_WINDOW {
                found.push(ry);
            }
        }
        assert_eq!(
            found.len(),
            1,
            "seam {}|{} at row {rx}: expected exactly one matching row, got {found:?}",
            a.name,
            b.name
        );
        found[0]
    }

    /// Walk from row `r0` of `start` through `seq`, attaching blocks on the
    /// right, and return each block's cells plus the final (block, row).
    fn walk_right(&self, start: char, r0: i64, seq: &[char]) -> (Vec<bool>, char, i64) {
        let (mut cur, mut r) = (start, r0);
        let mut bits = vec![];
        for &n in seq {
            let rn = Self::match_seam(self.get(cur), r, self.get(n), true);
            bits.extend_from_slice(self.get(n).row(rn).1);
            cur = n;
            r = rn;
        }
        (bits, cur, r)
    }

    /// Same as [`Self::walk_right`] but attaching on the left; `seq` is in
    /// leftward order and the returned cells are in normal left-to-right order.
    fn walk_left(&self, start: char, r0: i64, seq: &[char]) -> (Vec<bool>, char, i64) {
        let (mut cur, mut r) = (start, r0);
        let mut chunks: Vec<&[bool]> = vec![];
        for &n in seq {
            let rn = Self::match_seam(self.get(cur), r, self.get(n), false);
            chunks.push(self.get(n).row(rn).1);
            cur = n;
            r = rn;
        }
        let bits = chunks.into_iter().rev().flatten().copied().collect();
        (bits, cur, r)
    }

    /// Repeat `unit` to the right of (`start`, `r0`) until the row phase at the
    /// start of a repetition recurs. Returns (prefix cells, one period of cells).
    fn periodic_right(&self, start: char, r0: i64, unit: &[char]) -> (Vec<bool>, Vec<bool>) {
        let mut seen: HashMap<i64, usize> = HashMap::new();
        let mut bits = vec![];
        let (mut cur, mut r) = (start, r0);
        loop {
            let entry = Self::match_seam(self.get(cur), r, self.get(unit[0]), true);
            let key = self.get(unit[0]).phase(entry);
            if let Some(&at) = seen.get(&key) {
                return (bits[..at].to_vec(), bits[at..].to_vec());
            }
            seen.insert(key, bits.len());
            let (b, c, rr) = self.walk_right(cur, r, unit);
            bits.extend(b);
            cur = c;
            r = rr;
        }
    }

    /// Mirror image of [`Self::periodic_right`]; `unit_leftward` is in leftward
    /// order. Returns (one period, prefix) in left-to-right order.
    fn periodic_left(&self, start: char, r0: i64, unit_leftward: &[char]) -> (Vec<bool>, Vec<bool>) {
        let mut seen: HashMap<i64, usize> = HashMap::new();
        // Chunks of one repetition each, in leftward order.
        let mut reps: Vec<Vec<bool>> = vec![];
        let (mut cur, mut r) = (start, r0);
        loop {
            let entry = Self::match_seam(self.get(cur), r, self.get(unit_leftward[0]), false);
            let key = self.get(unit_leftward[0]).phase(entry);
            if let Some(&at) = seen.get(&key) {
                let cat = |rs: &[Vec<bool>]| rs.iter().rev().flatten().copied().collect::<Vec<_>>();
                return (cat(&reps[at..]), cat(&reps[..at]));
            }
            seen.insert(key, reps.len());
            let (b, c, rr) = self.walk_left(cur, r, unit_leftward);
            reps.push(b);
            cur = c;
            r = rr;
        }
    }
}

/// Block sequence for the central region, after the initial `C`.
pub fn center_sequence(tape: &[bool]) -> Result<Vec<char>> {
    if tape.is_empty() {
        return Err(Error::new("cook", "the initial tape must not be empty"));
    }
    let mut seq: Vec<char> = tape.iter().flat_map(|&y| [if y { 'F' } else { 'E' }, 'D']).collect();
    *seq.last_mut().unwrap() = 'G';
    Ok(seq)
}

/// Block sequence for one period of the right-hand side.
pub fn right_sequence(appendants: &[Vec<bool>]) -> Result<Vec<char>> {
    match appendants.first() {
        None => return Err(Error::new("cook", "no appendants")),
        Some(a) if a.is_empty() => {
            return Err(Error::new(
                "cook",
                "the first appendant must be non-empty (Cook's construction has no prepared short leader block)",
            ))
        }
        _ => {}
    }
    let mut seq = vec![];
    for a in appendants {
        if a.is_empty() {
            seq.push('L');
            continue;
        }
        let start = seq.len();
        for &y in a {
            seq.extend(if y { ['I', 'I'] } else { ['I', 'J'] });
        }
        // The very first I becomes KH.
        seq.splice(start..start + 1, ['K', 'H']);
    }
    // Move the initial K to the very end.
    let k = seq.remove(0);
    debug_assert_eq!(k, 'K');
    seq.push(k);
    Ok(seq)
}

/// Spacing between ossifiers on the left-hand side.
pub fn ossifier_spacing(appendants: &[Vec<bool>]) -> usize {
    let ys: usize = appendants.iter().map(|a| a.iter().filter(|&&b| b).count()).sum();
    let ns: usize = appendants.iter().map(|a| a.iter().filter(|&&b| !b).count()).sum();
    let nonempty = appendants.iter().filter(|a| !a.is_empty()).count();
    let empty = appendants.len() - nonempty;
    76 * ys + 80 * ns + 60 * nonempty + 43 * empty
}

/// One period of the left-hand side in left-to-right order: `[A]^v B [A]^13 B [A]^11 B [A]^12 B`.
pub fn left_sequence(v: usize) -> Vec<char> {
    let mut seq = vec![];
    for n in [v, 13, 11, 12] {
        seq.extend(std::iter::repeat_n('A', n));
        seq.push('B');
    }
    seq
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Allow appendant lengths that are not multiples of 6. Cook's construction
    /// is only guaranteed to work if every appendant that can ever be rejected
    /// has a length divisible by 6.
    pub allow_any_length: bool,
    /// Longest run of consecutive passes through the appendant list in which
    /// nothing is appended (while the system has not halted). Cook's formula
    /// for `v` assumes 0, which holds for systems compiled from a Turing
    /// machine; other systems need a bound here (see [`gh_cts::Cts::max_idle_cycles`]),
    /// which scales `v` by `idle_cycles + 1`. Getting it too small makes the
    /// construction signal a halt that did not happen.
    pub idle_cycles: usize,
    /// Override the ossifier spacing `v` completely.
    pub ossifier_spacing: Option<usize>,
}

/// Where the parts of a compiled pattern came from.
#[derive(Debug, Clone)]
pub struct Layout {
    pub pattern: Pattern,
    /// Index in `pattern.center` where block C's row starts.
    pub c_start: usize,
    /// Column of block C's row inside block C's own coordinates.
    pub c_column: i64,
}

/// Compile using row `t0 + dt` of block C, i.e. the state at generation `dt`
/// (as long as `dt` stays within the rows of C given in the paper).
pub fn compile_at(cts: &Cts, opts: &Options, dt: i64) -> Result<Layout> {
    if !opts.allow_any_length {
        if let Some((i, a)) = cts.appendants.iter().enumerate().find(|(_, a)| a.len() % 6 != 0) {
            return Err(Error::new(
                "cook",
                format!(
                    "appendant {i} has length {}, not a multiple of 6; expand the system \
                     (Cook 2009, section 1) or set allow_any_length",
                    a.len()
                ),
            ));
        }
    }
    let blocks = Blocks::standard();
    let c = blocks.get('C');
    let rc = blocks.c_t0 + dt;
    if !c.valid(rc) {
        return Err(Error::new("cook", format!("block C has no row for generation {dt}")));
    }

    let (center_bits, last, r_last) = blocks.walk_right('C', rc, &center_sequence(&cts.tape)?);
    let (right_prefix, right) = blocks.periodic_right(last, r_last, &right_sequence(&cts.appendants)?);

    let v = opts
        .ossifier_spacing
        .unwrap_or_else(|| ossifier_spacing(&cts.appendants) * (opts.idle_cycles + 1));
    let mut leftward = left_sequence(v);
    leftward.reverse();
    let (left, left_prefix) = blocks.periodic_left('C', rc, &leftward);

    let c_bits = c.row(rc).1;
    let mut center = left_prefix;
    let c_start = center.len();
    center.extend_from_slice(c_bits);
    center.extend(center_bits);
    center.extend(right_prefix);
    Ok(Layout { pattern: Pattern { left, center, right }, c_start, c_column: c.left(rc) })
}

pub fn compile(cts: &Cts, opts: &Options) -> Result<Pattern> {
    compile_at(cts, opts, 0).map(|l| l.pattern)
}

/// The cyclic tag system -> Rule 110 lowering as a pipeline pass.
#[derive(Default)]
pub struct CtsToRule110 {
    pub options: Options,
}

impl Pass for CtsToRule110 {
    type In = Cts;
    type Out = Pattern;

    fn name(&self) -> &'static str {
        "cts-to-rule110"
    }

    fn run(&self, input: Cts, _ctx: &mut Ctx) -> Result<Pattern> {
        compile(&input, &self.options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn y(s: &str) -> Vec<bool> {
        s.chars().map(|c| c == 'Y').collect()
    }

    #[test]
    fn sequences_match_the_paper() {
        // Cook 2009, section 1.4: {YN, NYYN, ∅, ∅} -> HIIJKHJIIIIIJLLK
        let apps = vec![y("YN"), y("NYYN"), vec![], vec![]];
        let s: String = right_sequence(&apps).unwrap().into_iter().collect();
        assert_eq!(s, "HIIJKHJIIIIIJLLK");
        // tape NNYN -> CEDEDFDEG (C is added by the compiler)
        let s: String = center_sequence(&y("NNYN")).unwrap().into_iter().collect();
        assert_eq!(s, "EDEDFDEG");
    }

    #[test]
    fn spacing_formula() {
        let apps = vec![y("YN"), y("NYYN"), vec![], vec![]];
        assert_eq!(ossifier_spacing(&apps), 76 * 3 + 80 * 3 + 60 * 2 + 43 * 2);
    }

    #[test]
    fn blocks_load() {
        let b = Blocks::standard();
        for n in "ABCDEFGHIJKL".chars() {
            assert!(!b.get(n).rows.is_empty(), "block {n}");
        }
        assert_eq!(b.c_t0, 48);
    }

    #[test]
    fn rejects_bad_systems() {
        let o = Options::default();
        assert!(compile(&Cts::new(vec![y("YYY")], y("Y")), &o).is_err()); // length 3
        assert!(compile(&Cts::new(vec![vec![], y("YYYYYY")], y("Y")), &o).is_err()); // empty first
        assert!(compile(&Cts::new(vec![y("YYYYYY")], vec![]), &o).is_err()); // empty tape
    }
}
