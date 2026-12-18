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

//! Bit-packed Rule 110 simulator on a finite row.
//!
//! Cell `i` lives in word `i / 64`, bit `i % 64`. Cells outside the row are 0,
//! so wrong values creep in from both edges at most one cell per generation;
//! [`crate::pattern::Universe`] pads the row so the region you look at stays exact.

#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    words: Vec<u64>,
    len: usize,
}

impl Row {
    pub fn zeros(len: usize) -> Self {
        Self { words: vec![0; len.div_ceil(64)], len }
    }

    pub fn from_bits(bits: &[bool]) -> Self {
        let mut r = Self::zeros(bits.len());
        for (i, &b) in bits.iter().enumerate() {
            if b {
                r.words[i / 64] |= 1 << (i % 64);
            }
        }
        r
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> bool {
        self.words[i / 64] >> (i % 64) & 1 == 1
    }

    pub fn bits(&self, range: std::ops::Range<usize>) -> Vec<bool> {
        range.map(|i| self.get(i)).collect()
    }

    pub fn to_bits(&self) -> Vec<bool> {
        self.bits(0..self.len)
    }

    /// Advance one generation into `out` (resized as needed).
    ///
    /// Rule 110 (01101110): `next = (c XOR r) OR (c AND NOT l)`.
    pub fn step_into(&self, out: &mut Row) {
        let n = self.words.len();
        out.len = self.len;
        out.words.resize(n, 0);
        let w = &self.words;
        for k in 0..n {
            let c = w[k];
            let prev = if k > 0 { w[k - 1] } else { 0 };
            let next = if k + 1 < n { w[k + 1] } else { 0 };
            let l = (c << 1) | (prev >> 63);
            let r = (c >> 1) | (next << 63);
            out.words[k] = (c ^ r) | (c & !l);
        }
        let tail = self.len % 64;
        if tail != 0 {
            out.words[n - 1] &= (1u64 << tail) - 1;
        }
    }

    /// Word `k` of the row shifted right by `j` bits (cell `i + j` lands at bit `i`).
    fn shifted_word(&self, k: usize, j: usize) -> u64 {
        let (q, s) = (j / 64, j % 64);
        let at = |i: usize| self.words.get(i).copied().unwrap_or(0);
        if s == 0 {
            at(k + q)
        } else {
            (at(k + q) >> s) | (at(k + q + 1) << (64 - s))
        }
    }

    /// All positions `i` in `range` where the cells `i .. i + pat.len()` equal
    /// `pat` (the match must lie entirely inside `range`). Word-parallel.
    pub fn find_all(&self, pat: &[bool], range: std::ops::Range<usize>) -> Vec<usize> {
        let mut hits = vec![];
        if pat.is_empty() || range.len() < pat.len() {
            return hits;
        }
        let last_start = range.end - pat.len();
        for k in range.start / 64..=last_start / 64 {
            let mut m = !0u64;
            for (j, &b) in pat.iter().enumerate() {
                let w = self.shifted_word(k, j);
                m &= if b { w } else { !w };
                if m == 0 {
                    break;
                }
            }
            while m != 0 {
                let i = k * 64 + m.trailing_zeros() as usize;
                m &= m - 1;
                if i >= range.start && i <= last_start {
                    hits.push(i);
                }
            }
        }
        hits
    }

    pub fn step(&self) -> Row {
        let mut out = Row::zeros(0);
        self.step_into(&mut out);
        out
    }
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s: String = (0..self.len).map(|i| if self.get(i) { '1' } else { '0' }).collect();
        write!(f, "Row({s})")
    }
}

pub fn bits_from_str(s: &str) -> Vec<bool> {
    s.bytes().filter(|b| *b == b'0' || *b == b'1').map(|b| b == b'1').collect()
}

pub fn bits_to_str(bits: &[bool]) -> String {
    bits.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straightforward per-cell reference implementation.
    fn naive_step(b: &[bool]) -> Vec<bool> {
        (0..b.len())
            .map(|i| {
                let l = i > 0 && b[i - 1];
                let c = b[i];
                let r = i + 1 < b.len() && b[i + 1];
                let idx = (l as u8) << 2 | (c as u8) << 1 | r as u8;
                110u8 >> idx & 1 == 1
            })
            .collect()
    }

    #[test]
    fn matches_naive_rule() {
        // Pseudo-random row crossing several word boundaries.
        let mut x: u64 = 0x9E3779B97F4A7C15;
        let bits: Vec<bool> = (0..300)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x & 1 == 1
            })
            .collect();
        let mut naive = bits.clone();
        let mut row = Row::from_bits(&bits);
        for _ in 0..50 {
            naive = naive_step(&naive);
            row = row.step();
            assert_eq!(row.to_bits(), naive);
        }
    }

    #[test]
    fn find_all_matches_naive_search() {
        let mut x: u64 = 12345;
        let bits: Vec<bool> = (0..1000)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                x >> 62 != 0
            })
            .collect();
        let row = Row::from_bits(&bits);
        let pat = bits_from_str("1101");
        let naive: Vec<usize> = (100..900 - pat.len() + 1).filter(|&i| bits[i..i + 4] == pat[..]).collect();
        assert_eq!(row.find_all(&pat, 100..900), naive);
    }

    #[test]
    fn single_cell_grows_left() {
        let mut bits = vec![false; 10];
        bits[8] = true;
        let row = Row::from_bits(&bits).step();
        assert_eq!(bits_to_str(&row.to_bits()), "0000000110");
    }
}
