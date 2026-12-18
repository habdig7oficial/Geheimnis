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

//! Compile a cyclic tag system and look for Cook's halting signature.
//! usage: cargo run --release --example halt -- <file.cts> <gens>
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cts = gh_cts::Cts::parse(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let gens: u64 = a[1].parse().unwrap();
    let idle = cts.max_idle_cycles(1_000_000);
    let opts = gh_rule110::Options { idle_cycles: idle, ..Default::default() };
    println!("idle cycles (first 10^6 steps): {idle}");
    let p = gh_rule110::compile(&cts, &opts).unwrap();
    println!("pattern: left {} / centre {} / right {} cells", p.left.len(), p.center.len(), p.right.len());
    let t = std::time::Instant::now();
    let h = gh_rule110::decode::find_halt(&p, gens, gens as usize);
    println!("{:?} after {:.1?}", h, t.elapsed());
}
