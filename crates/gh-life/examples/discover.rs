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

//! Development tool: find the crossing at which an SE glider stream and a SW
//! glider stream annihilate glider-for-glider, robustly for arbitrary gaps.
use gh_life::{gadgets, Cells, Grid, Orient};

fn gun(o: Orient, tx: i64, ty: i64, tau: u64) -> Cells {
    let mut g = Grid::around(&gadgets::gosper_gun().transform(o), 60);
    g.run(tau);
    let b = gadgets::gosper_gun().transform(o).bbox().unwrap();
    Cells::from_iter(g.cells().0.into_iter().filter(|&(x, y)| x >= b.0 - 2 && x <= b.2 + 2 && y >= b.1 - 2 && y <= b.3 + 2))
        .translate(tx, ty)
}

/// Group cells into objects (cells within Chebyshev distance 2).
fn components(c: &Cells) -> Vec<Cells> {
    let pts: Vec<(i64, i64)> = c.0.iter().copied().collect();
    let mut parent: Vec<usize> = (0..pts.len()).collect();
    fn find(p: &mut Vec<usize>, i: usize) -> usize { if p[i] != i { let r = find(p, p[i]); p[i] = r; } p[i] }
    for i in 0..pts.len() { for j in i + 1..pts.len() {
        if (pts[i].0 - pts[j].0).abs() <= 2 && (pts[i].1 - pts[j].1).abs() <= 2 { let (a, b) = (find(&mut parent, i), find(&mut parent, j)); parent[a] = b; }
    } }
    let mut groups: std::collections::BTreeMap<usize, Cells> = Default::default();
    for i in 0..pts.len() { let r = find(&mut parent, i); groups.entry(r).or_default().0.insert(pts[i]); }
    groups.into_values().collect()
}

fn main() {
    let mut good = vec![];
    for d in -3i64..=3 {
        for tau in 0..30u64 {
            let mut cells = gun(Orient::IDENTITY, 0, 0, 0);
            cells.union_with(&gun(Orient::FLIP_X, 250 + d, 30, tau));
            let mut g = Grid::new(-120, -60, 560, 520);
            g.add(&cells);
            g.run(900);
            let (cx, cy) = ((280 + d) / 2, (254 + d) / 2);
            // upstream gliders of each stream, nearest the crossing first
            let objs = components(&g.cells());
            let mut se: Vec<Cells> = objs.iter().filter(|o| o.len() == 5 && o.0.iter().all(|&(x, y)| (x - y - 13).abs() <= 5 && x + y < cx + cy && y > 15)).cloned().collect();
            let mut sw: Vec<Cells> = objs.iter().filter(|o| o.len() == 5 && o.0.iter().all(|&(x, y)| (x + y - 267 - d).abs() <= 5 && y - x < cy - cx && y > 45)).cloned().collect();
            se.sort_by_key(|o| -(o.0.iter().next().unwrap().0 + o.0.iter().next().unwrap().1));
            sw.sort_by_key(|o| -{ let p = o.0.iter().next().unwrap(); p.1 - p.0 });
            let n = se.len().min(sw.len()).min(8);
            if n < 6 { continue; }
            let mut ok = true;
            let mut rng: u64 = 7 + tau + 100 * d as u64;
            for trial in 0..24 {
                let mut test = Cells::new();
                let (mut exp_se, mut exp_sw) = (0, 0);
                for i in 0..n {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let (a, b) = if trial == 0 { (true, true) } else { (rng >> 40 & 1 == 1, rng >> 50 & 1 == 1) };
                    if a { test.union_with(&se[i]); }
                    if b { test.union_with(&sw[i]); }
                    exp_se += (a && !b) as usize;
                    exp_sw += (b && !a) as usize;
                }
                let mut t = Grid::new(-120, -60, 560, 560);
                t.add(&test);
                t.run(400);
                let c = t.cells();
                let got_se = c.0.iter().filter(|&&(x, y)| (x - y - 13).abs() <= 5 && x + y > cx + cy + 4).count();
                let got_sw = c.0.iter().filter(|&&(x, y)| (x + y - 267 - d).abs() <= 5 && y - x > cy - cx + 4).count();
                if got_se != 5 * exp_se || got_sw != 5 * exp_sw || c.len() != 5 * (exp_se + exp_sw) { ok = false; break; }
            }
            if ok { good.push((d, tau)); }
        }
    }
    println!("robust crossings (d, tau): {good:?}");
}
