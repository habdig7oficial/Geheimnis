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

//! Print mismatching rows of a netlist's truth table (Life vs interpreter).
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    for src in std::env::args().skip(1) {
        let n = Netlist::parse(&src.replace("\\n", "\n")).unwrap();
        let c = compile(&n).unwrap();
        let k = n.inputs.len();
        let mut bad = vec![];
        for i in 0..1u32 << k {
            let bits: Vec<bool> = (0..k).map(|j| i >> j & 1 == 1).collect();
            let (got, want) = (c.run(&bits), n.eval(&bits).unwrap());
            if got != want { bad.push(format!("{bits:?}: life {got:?} want {want:?}")); }
        }
        println!("{:40} {}", src, if bad.is_empty() { "OK".to_string() } else { bad.join("; ") });
    }
}
