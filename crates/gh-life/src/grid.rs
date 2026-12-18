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

//! Bit-packed Game of Life simulator on a finite grid (cells outside are dead).

use crate::cells::Cells;

#[derive(Clone)]
pub struct Grid {
    /// Coordinates of the grid's top-left cell in pattern space.
    pub x0: i64,
    pub y0: i64,
    pub width: usize,
    pub height: usize,
    wpr: usize,
    words: Vec<u64>,
    scratch: Vec<u64>,
    pub generation: u64,
}

impl Grid {
    pub fn new(x0: i64, y0: i64, width: usize, height: usize) -> Self {
        let wpr = width.div_ceil(64).max(1);
        Self {
            x0,
            y0,
            width,
            height,
            wpr,
            words: vec![0; wpr * height],
            scratch: vec![0; wpr * height],
            generation: 0,
        }
    }

    /// A grid holding `cells` with `margin` dead cells on every side.
    pub fn around(cells: &Cells, margin: i64) -> Self {
        let (a, b, c, d) = cells.bbox().unwrap_or((0, 0, 0, 0));
        let mut g = Grid::new(a - margin, b - margin, (c - a + 1 + 2 * margin) as usize, (d - b + 1 + 2 * margin) as usize);
        g.add(cells);
        g
    }

    pub fn contains(&self, x: i64, y: i64) -> bool {
        let (gx, gy) = (x - self.x0, y - self.y0);
        gx >= 0 && gy >= 0 && (gx as usize) < self.width && (gy as usize) < self.height
    }

    pub fn set(&mut self, x: i64, y: i64, alive: bool) {
        assert!(self.contains(x, y), "cell ({x}, {y}) outside the grid");
        let (gx, gy) = ((x - self.x0) as usize, (y - self.y0) as usize);
        let w = &mut self.words[gy * self.wpr + gx / 64];
        if alive {
            *w |= 1 << (gx % 64);
        } else {
            *w &= !(1 << (gx % 64));
        }
    }

    pub fn get(&self, x: i64, y: i64) -> bool {
        if !self.contains(x, y) {
            return false;
        }
        let (gx, gy) = ((x - self.x0) as usize, (y - self.y0) as usize);
        self.words[gy * self.wpr + gx / 64] >> (gx % 64) & 1 == 1
    }

    pub fn add(&mut self, cells: &Cells) {
        for &(x, y) in &cells.0 {
            self.set(x, y, true);
        }
    }

    pub fn population(&self) -> u64 {
        self.words.iter().map(|w| w.count_ones() as u64).sum()
    }

    /// Live cells inside the inclusive box.
    pub fn count_in(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> usize {
        let mut n = 0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                n += self.get(x, y) as usize;
            }
        }
        n
    }

    pub fn cells(&self) -> Cells {
        let mut c = Cells::new();
        for gy in 0..self.height {
            for k in 0..self.wpr {
                let mut w = self.words[gy * self.wpr + k];
                while w != 0 {
                    let b = w.trailing_zeros() as usize;
                    w &= w - 1;
                    c.0.insert((self.x0 + (k * 64 + b) as i64, self.y0 + gy as i64));
                }
            }
        }
        c
    }

    /// Raw rows for rendering: `wpr` words per row, bit `i` of word `k` = column `64k + i`.
    pub fn words(&self) -> (&[u64], usize) {
        (&self.words, self.wpr)
    }

    pub fn step(&mut self) {
        let (h, wpr) = (self.height, self.wpr);
        let words = &self.words;
        let at = |y: isize, k: isize| -> u64 {
            if y < 0 || y >= h as isize || k < 0 || k >= wpr as isize {
                0
            } else {
                words[y as usize * wpr + k as usize]
            }
        };
        let tail_mask = if self.width % 64 == 0 { !0 } else { (1u64 << (self.width % 64)) - 1 };
        for y in 0..h as isize {
            for k in 0..wpr as isize {
                let mut b0 = 0u64;
                let mut b1 = 0u64;
                let mut b2 = 0u64; // count >= 4
                let mut add = |x: u64| {
                    let c0 = b0 & x;
                    b0 ^= x;
                    let c1 = b1 & c0;
                    b1 ^= c0;
                    b2 |= c1;
                };
                for dy in [-1isize, 0, 1] {
                    let (p, c, n) = (at(y + dy, k - 1), at(y + dy, k), at(y + dy, k + 1));
                    let left = (c << 1) | (p >> 63); // cell x sees x-1
                    let right = (c >> 1) | (n << 63); // cell x sees x+1
                    add(left);
                    add(right);
                    if dy != 0 {
                        add(c);
                    }
                }
                let alive = at(y, k);
                let three = b0 & b1 & !b2;
                let two = !b0 & b1 & !b2;
                let mut next = three | (alive & two);
                if k as usize == wpr - 1 {
                    next &= tail_mask;
                }
                self.scratch[y as usize * wpr + k as usize] = next;
            }
        }
        std::mem::swap(&mut self.words, &mut self.scratch);
        self.generation += 1;
    }

    pub fn run(&mut self, gens: u64) {
        for _ in 0..gens {
            self.step();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_step(c: &Cells) -> Cells {
        let mut counts = std::collections::HashMap::new();
        for &(x, y) in &c.0 {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if (dx, dy) != (0, 0) {
                        *counts.entry((x + dx, y + dy)).or_insert(0) += 1;
                    }
                }
            }
        }
        Cells(counts.into_iter().filter(|(p, n)| *n == 3 || (*n == 2 && c.0.contains(p))).map(|(p, _)| p).collect())
    }

    #[test]
    fn matches_naive_rule_on_soup() {
        let mut s: u64 = 99;
        let soup = Cells::from_iter((0..40).flat_map(|y| (0..150).map(move |x| (x, y))).filter(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            s >> 62 == 0
        }));
        let mut g = Grid::around(&soup, 80);
        let mut naive = soup;
        for _ in 0..40 {
            g.step();
            naive = naive_step(&naive);
            assert_eq!(g.cells(), naive);
        }
    }

    #[test]
    fn glider_moves_diagonally() {
        let glider = Cells::from_rle("bo$2bo$3o!").unwrap();
        let mut g = Grid::around(&glider, 20);
        g.run(4);
        assert_eq!(g.cells(), glider.translate(1, 1));
    }
}
