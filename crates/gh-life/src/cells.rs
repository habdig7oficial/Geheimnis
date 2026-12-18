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

//! Sparse cell sets, geometric transforms and RLE input/output.

use std::collections::BTreeSet;

/// A finite set of live cells, `(x, y)` with y growing downward.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cells(pub BTreeSet<(i64, i64)>);

/// One of the 8 symmetries of the square grid, applied as
/// `(x, y) -> (xx*x + xy*y, yx*x + yy*y)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orient {
    pub xx: i64,
    pub xy: i64,
    pub yx: i64,
    pub yy: i64,
}

impl Orient {
    pub const IDENTITY: Orient = Orient { xx: 1, xy: 0, yx: 0, yy: 1 };
    /// Mirror left-right.
    pub const FLIP_X: Orient = Orient { xx: -1, xy: 0, yx: 0, yy: 1 };
    /// Mirror top-bottom.
    pub const FLIP_Y: Orient = Orient { xx: 1, xy: 0, yx: 0, yy: -1 };
    /// Rotate 180 degrees.
    pub const ROT180: Orient = Orient { xx: -1, xy: 0, yx: 0, yy: -1 };

    pub fn all() -> [Orient; 8] {
        let mut v = [Self::IDENTITY; 8];
        let mut i = 0;
        for (xx, xy, yx, yy) in [(1, 0, 0, 1), (0, 1, 1, 0)] {
            for sx in [1, -1] {
                for sy in [1, -1] {
                    v[i] = Orient { xx: xx * sx, xy: xy * sx, yx: yx * sy, yy: yy * sy };
                    i += 1;
                }
            }
        }
        v
    }

    pub fn apply(&self, (x, y): (i64, i64)) -> (i64, i64) {
        (self.xx * x + self.xy * y, self.yx * x + self.yy * y)
    }
}

impl Cells {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_iter(it: impl IntoIterator<Item = (i64, i64)>) -> Self {
        Cells(it.into_iter().collect())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn translate(&self, dx: i64, dy: i64) -> Cells {
        Cells(self.0.iter().map(|&(x, y)| (x + dx, y + dy)).collect())
    }

    pub fn transform(&self, o: Orient) -> Cells {
        Cells(self.0.iter().map(|&c| o.apply(c)).collect())
    }

    pub fn union_with(&mut self, other: &Cells) {
        self.0.extend(other.0.iter().copied());
    }

    /// `(min_x, min_y, max_x, max_y)` inclusive, or `None` if empty.
    pub fn bbox(&self) -> Option<(i64, i64, i64, i64)> {
        let mut it = self.0.iter();
        let &(x0, y0) = it.next()?;
        Some(it.fold((x0, y0, x0, y0), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y))))
    }

    /// Parse RLE (the header line is optional; rule must be Life if given).
    pub fn from_rle(src: &str) -> Result<Cells, String> {
        let mut cells = Cells::new();
        let (mut x, mut y) = (0i64, 0i64);
        let mut num = String::new();
        for line in src.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.starts_with('x') || line.is_empty() {
                continue;
            }
            for ch in line.chars() {
                if ch.is_ascii_digit() {
                    num.push(ch);
                    continue;
                }
                let n: i64 = if num.is_empty() { 1 } else { num.parse().unwrap() };
                num.clear();
                match ch {
                    'b' | '.' => x += n,
                    'o' | 'A' => {
                        for i in 0..n {
                            cells.0.insert((x + i, y));
                        }
                        x += n;
                    }
                    '$' => {
                        y += n;
                        x = 0;
                    }
                    '!' => return Ok(cells),
                    c if c.is_whitespace() => {}
                    c => return Err(format!("unexpected RLE character {c:?}")),
                }
            }
        }
        Ok(cells)
    }

    /// Standard Life RLE with a `x = .., y = .., rule = B3/S23` header.
    pub fn to_rle(&self) -> String {
        let Some((x0, y0, x1, y1)) = self.bbox() else {
            return "x = 0, y = 0, rule = B3/S23\n!\n".into();
        };
        let mut body = String::new();
        let mut items: Vec<String> = vec![];
        let mut pending_rows = 0;
        for y in y0..=y1 {
            let row: Vec<bool> = (x0..=x1).map(|x| self.0.contains(&(x, y))).collect();
            let last = row.iter().rposition(|&b| b);
            let Some(last) = last else {
                pending_rows += 1;
                continue;
            };
            if y > y0 {
                items.push(rle_item(pending_rows + 1, '$'));
            }
            pending_rows = 0;
            let mut i = 0;
            while i <= last {
                let b = row[i];
                let mut j = i;
                while j <= last && row[j] == b {
                    j += 1;
                }
                items.push(rle_item(j - i, if b { 'o' } else { 'b' }));
                i = j;
            }
        }
        let mut line = String::new();
        for it in items {
            if line.len() + it.len() > 70 {
                body.push_str(&line);
                body.push('\n');
                line.clear();
            }
            line.push_str(&it);
        }
        body.push_str(&line);
        body.push_str("!\n");
        format!("x = {}, y = {}, rule = B3/S23\n{body}", x1 - x0 + 1, y1 - y0 + 1)
    }
}

fn rle_item(n: usize, c: char) -> String {
    if n == 1 {
        c.to_string()
    } else {
        format!("{n}{c}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_roundtrip() {
        let glider = Cells::from_rle("bo$2bo$3o!").unwrap();
        assert_eq!(glider.len(), 5);
        assert_eq!(Cells::from_rle(&glider.to_rle()).unwrap(), glider);
        let gap = Cells::from_iter([(0, 0), (3, 4)]);
        assert_eq!(Cells::from_rle(&gap.to_rle()).unwrap(), gap);
    }

    #[test]
    fn orientations_are_distinct() {
        let g = Cells::from_rle("bo$2bo$3o!").unwrap();
        let mut seen: Vec<Cells> = vec![];
        for o in Orient::all() {
            let t = g.transform(o);
            let (x0, y0, _, _) = t.bbox().unwrap();
            let t = t.translate(-x0, -y0);
            assert!(!seen.contains(&t));
            seen.push(t);
        }
    }
}
