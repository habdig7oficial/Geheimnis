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

use gh_life::{gadgets, Grid, Orient};
fn main() {
    for (name, o) in [("SE", Orient::IDENTITY), ("SW", Orient::FLIP_X)] {
        let mut g = Grid::new(-200, -50, 400, 300);
        g.add(&gadgets::gosper_gun().transform(o));
        g.run(200);
        let far: Vec<_> = g.cells().0.into_iter().filter(|&(_, y)| y > 30).collect();
        let diag: Vec<i64> = far.iter().map(|&(x, y)| if name == "SE" { x - y } else { x + y }).collect();
        println!("{name}: lane coordinate range {:?}..{:?}; sample {:?}", diag.iter().min(), diag.iter().max(), &far[..10]);
    }
}
