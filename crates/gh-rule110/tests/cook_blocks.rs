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

//! The compiled t = 0 row, evolved for t generations, must equal the row that
//! Cook's blocks give for generation t. This checks the block data, the seam
//! matching and the periodic sides against each other, cell by cell.
use gh_cts::Cts;
use gh_rule110::cook::{compile_at, Options};
use gh_rule110::Universe;

fn check(cts: &Cts, gens: &[i64], window: isize) {
    let opts = Options::default();
    let l0 = compile_at(cts, &opts, 0).unwrap();
    let max = *gens.iter().max().unwrap() as u64;
    let mut u = Universe::new(&l0.pattern, max, window as usize + 50, window as usize + 50);
    for &t in gens {
        while (u.generation as i64) < t {
            u.step();
        }
        let lt = compile_at(cts, &opts, t).unwrap();
        // Block C's cells moved by (c_column(t) - c_column(0)) columns.
        let shift = (lt.c_column - l0.c_column) as isize;
        let sim = u.cells(-window..window);
        let u_t = Universe::new(&lt.pattern, 0, window as usize + 200, window as usize + 200);
        let off = lt.c_start as isize - l0.c_start as isize - shift;
        let expect = u_t.cells(-window + off..window + off);
        let diffs: Vec<isize> = (0..sim.len()).filter(|&i| sim[i] != expect[i]).map(|i| i as isize - window).collect();
        assert!(
            diffs.is_empty(),
            "generation {t}: {} cells differ, first at {:?}",
            diffs.len(),
            &diffs[..diffs.len().min(5)]
        );
    }
}

#[test]
fn evolution_matches_blocks_small_system() {
    // From the paper: {YYYYYY, ∅, NNNNNN, ∅} with tape Y.
    let cts = Cts::from_strs(&["111111", "", "000000", ""], "1").unwrap();
    check(&cts, &[1, 2, 3, 10, 29, 30, 31, 45], 3000);
}

#[test]
fn evolution_matches_blocks_mixed_tape() {
    let cts = Cts::from_strs(&["110100", "000000", "", "101011"], "1001").unwrap();
    check(&cts, &[1, 7, 30, 51], 4000);
}
