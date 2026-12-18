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

use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let src = std::fs::read_to_string(&args[0]).unwrap();
    let n = Netlist::parse(&src).unwrap();
    let c = compile(&n).unwrap();
    let r = c.bbox();
    println!("size {}x{}, parts {}, settle {}", r.x1 - r.x0, r.y1 - r.y0, c.parts.len(), c.settle);
    let bits: Vec<bool> = args[1].chars().map(|c| c == '1').collect();
    {
        let mut g = c.grid(&bits);
        g.run(9000);
        let a = g.cells();
        g.run(30);
        let b = g.cells();
        let diff: Vec<(i64, i64)> = a.0.symmetric_difference(&b.0).copied().collect();
        let mut xs: Vec<(i64, i64)> = diff.clone();
        xs.sort();
        println!("non-periodic cells: {}", diff.len());
        // coarse clusters by 40x40 tiles
        let mut tiles = std::collections::BTreeMap::new();
        for (x, y) in diff { *tiles.entry((x.div_euclid(40) * 40, y.div_euclid(40) * 40)).or_insert(0) += 1; }
        println!("tiles: {:?}", tiles);
        for p in &c.parts { if let gh_life::synth::Part::Eater{x,y,dir} = p { if tiles.keys().any(|(tx,ty)| (tx - x).abs() < 80 && (ty - y).abs() < 80) { println!("near eater {dir:?} ({x},{y})"); } } }
        for p in &c.parts { if let gh_life::synth::Part::Gun{x,y,dir,..} = p { if tiles.keys().any(|(tx,ty)| (tx - x).abs() < 80 && (ty - y).abs() < 80) { println!("near gun {dir:?} ({x},{y})"); } } }
    }
    let mut g = c.grid(&bits);
    for t in 0..12 {
        g.run(c.settle / 4);
        let p = &c.probes[0].rect;
        println!("t={} probe s1 live={} pop={}", g.generation, g.count_in(p.x0, p.y0, p.x1, p.y1), g.population());
        let _ = t;
    }
}
#[allow(dead_code)]
fn unused() {}
