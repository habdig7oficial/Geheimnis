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

//! Every catalog glider, placed alone in ether, must keep being recognised as
//! a glider of the same family as it evolves. This checks the simulator and the
//! transcribed phase table against each other.
use gh_rule110::catalog::{Catalog, TokenKind, ETHER};
use gh_rule110::{automaton::bits_from_str, Pattern, Universe};

const GENS: u64 = 60;

/// Fraction of generations whose parse is "ether, gliders of one family, ether"
/// in the interior (the partial ethers at the window edges are ignored).
fn clean_fraction(cat: &Catalog, name: &str) -> f64 {
    let g = cat.get(name).unwrap();
    let e = bits_from_str(ETHER);
    let p = Pattern { left: e.clone(), center: g.bits.clone(), right: e };
    let mut u = Universe::new(&p, GENS, 280, 280);
    let mut clean = 0;
    for t in 0..=GENS {
        let row = u.exact_cells();
        let toks = cat.parse(&row);
        let first = toks.iter().position(|t| t.kind == TokenKind::Ether).unwrap();
        let last = toks.iter().rposition(|t| t.kind == TokenKind::Ether).unwrap();
        let inner = &toks[first..=last];
        let ok = inner.iter().all(|t| match t.kind {
            TokenKind::Ether => true,
            TokenKind::Glider(i) => cat.gliders[i].family() == g.family(),
            TokenKind::Unknown => false,
        }) && inner.iter().any(|t| matches!(t.kind, TokenKind::Glider(_)));
        clean += ok as u32;
        if t < GENS {
            u.step();
        }
    }
    clean as f64 / (GENS + 1) as f64
}

#[test]
fn particles_used_by_the_construction_are_stable() {
    let cat = Catalog::standard();
    let mut bad = vec![];
    for g in &cat.gliders {
        if !["A", "B", "C2", "E", "Ebar"].contains(&g.family()) {
            continue;
        }
        let f = clean_fraction(cat, &g.name);
        if f < 1.0 {
            bad.push(format!("{} ({:.0}%)", g.name, f * 100.0));
        }
    }
    assert!(bad.is_empty(), "unstable or misparsed: {bad:?}");
}

#[test]
fn whole_catalog_mostly_stable() {
    let cat = Catalog::standard();
    let mut report = vec![];
    for g in &cat.gliders {
        if g.family() == "gun" {
            continue; // guns emit gliders by design
        }
        let f = clean_fraction(cat, &g.name);
        if f < 0.9 {
            report.push(format!("{} ({:.0}%)", g.name, f * 100.0));
        }
    }
    eprintln!("catalog entries not cleanly tracked: {report:?}");
    assert!(report.len() < 10, "too many unstable entries: {report:?}");
}
