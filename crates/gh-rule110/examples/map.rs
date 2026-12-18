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

//! Coarse space-time map: '.' = chunk is pure ether (period 14), '#' = activity.
//! usage: cargo run --release --example map -- <gens> <every> <left> <right> <chunk> <file.cts|file.r110>
use gh_rule110::{Pattern, Universe};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| args[i].parse::<usize>().unwrap();
    let (gens, every, left, right, chunk) = (n(0) as u64, n(1) as u64, n(2), n(3), n(4));
    let src = std::fs::read_to_string(&args[5]).unwrap();
    let p = if args[5].ends_with(".cts") {
        gh_rule110::compile(&gh_cts::Cts::parse(&src).unwrap(), &Default::default()).unwrap()
    } else {
        Pattern::from_text(&src).unwrap()
    };
    let mut u = Universe::new(&p, gens, left, right);
    println!("origin at column {}", left / chunk);
    loop {
        if u.generation % every == 0 {
            let row = u.exact_cells();
            let line: String = row.chunks(chunk).map(|c| {
                if c.len() > 14 && (0..c.len() - 14).all(|i| c[i] == c[i + 14]) { '.' } else { '#' }
            }).collect();
            println!("{:6} {}", u.generation, line);
        }
        if u.generation == gens { break; }
        u.step();
    }
}
