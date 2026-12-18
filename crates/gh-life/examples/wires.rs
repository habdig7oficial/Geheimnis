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

//! List wires whose simulated value is wrong. usage: wires <netlist-src> <bits>
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = Netlist::parse(&a[0].replace("\\n", "\n")).unwrap();
    let c = compile(&n).unwrap();
    let bits: Vec<bool> = a[1].chars().map(|ch| ch == '1').collect();
    println!("{} wires", c.wires.len());
    for (w, got) in c.wrong_wires(&bits) {
        println!("WRONG: saw {got} at {:?} for {:?}", w.rect, w.expr);
    }
}
