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

//! Evolve a single catalog glider in ether and show the parse of each row.
//! usage: cargo run --example glider -- <name> <gens>
use gh_rule110::{catalog::{Catalog, ETHER}, automaton::bits_from_str, Pattern, Universe};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cat = Catalog::standard();
    let g = cat.get(&a[0]).expect("unknown glider");
    let gens: u64 = a[1].parse().unwrap();
    let e = bits_from_str(ETHER);
    let p = Pattern { left: e.clone(), center: g.bits.clone(), right: e };
    let mut u = Universe::new(&p, gens, 140, 140);
    loop {
        let row = u.exact_cells();
        println!("t={:3} {}", u.generation, cat.describe(&row, &cat.parse(&row)));
        if u.generation == gens { break; }
        u.step();
    }
}
