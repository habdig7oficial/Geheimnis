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

use gh_life::{gadgets, Cells, Grid, Orient};
fn gun(o: Orient, tx: i64, ty: i64, tau: u64) -> Cells {
    let mut g = Grid::around(&gadgets::gosper_gun().transform(o), 60);
    g.run(tau);
    let c = g.cells();
    let b = gadgets::gosper_gun().transform(o).bbox().unwrap();
    Cells::from_iter(c.0.into_iter().filter(|&(x, y)| x >= b.0 - 2 && x <= b.2 + 2 && y >= b.1 - 2 && y <= b.3 + 2)).translate(tx, ty)
}
fn main() {
    for (d, tau) in [(0i64, 0u64), (0, 5), (0, 1), (1, 4)] {
        let mut cells = gun(Orient::IDENTITY, 0, 0, 0);
        let sw = gun(Orient::FLIP_X, 250 + d, 30, tau);
        cells.union_with(&sw);
        let mut g = Grid::new(-120, -60, 560, 520);
        g.add(&cells);
        g.run(900);
        let (cx, cy) = ((280 + d) / 2, (254 + d) / 2);
        let c = g.cells();
        let count = |f: &dyn Fn(i64, i64) -> bool| c.0.iter().filter(|&&(x, y)| f(x, y)).count();
        let se_up = count(&|x, y| (x - y - 13).abs() <= 5 && x + y < cx + cy - 4 && y > 15);
        let se_dn = count(&|x, y| (x - y - 13).abs() <= 5 && x + y > cx + cy + 4);
        let sw_up = count(&|x, y| (x + y - 267 - d).abs() <= 5 && y - x < cy - cx - 4 && y > 45);
        let sw_dn = count(&|x, y| (x + y - 267 - d).abs() <= 5 && y - x > cy - cx + 4);
        println!("d={d} tau={tau}: sw gun cells {}, SE up {se_up} down {se_dn}, SW up {sw_up} down {sw_dn}, total {}", sw.len(), c.len());
    }
}
