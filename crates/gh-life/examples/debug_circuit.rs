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

//! usage: debug_circuit <netlist-src-with-\n> <input bits e.g. 10> <gens>
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = Netlist::parse(&a[0].replace("\\n", "\n")).unwrap();
    let c = compile(&n).unwrap();
    for p in &c.parts { println!("{p:?}"); }
    println!("probes {:?} settle {}", c.probes, c.settle);
    let bits: Vec<bool> = a[1].chars().map(|ch| ch == '1').collect();
    let mut g = c.grid(&bits);
    g.run(a[2].parse().unwrap());
    let cells = g.cells();
    let (x0, y0, x1, y1) = cells.bbox().unwrap();
    println!("bbox {:?}", (x0, y0, x1, y1));
    for y in (y0..=y1).step_by(2) {
        let row: String = (x0..=x1).step_by(2).map(|x| {
            let n = [(0,0),(1,0),(0,1),(1,1)].iter().filter(|(dx,dy)| cells.0.contains(&(x+dx, y+dy))).count();
            if n == 0 { '.' } else { '#' }
        }).collect();
        println!("{y:4} {row}");
    }
}
