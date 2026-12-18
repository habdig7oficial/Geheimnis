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

//! End-to-end semantics: the compiled Rule 110 pattern produces Cook's halting
//! signature exactly when the cyclic tag system halts (tape empties, or more
//! than `idle_cycles` passes in a row append nothing).
use gh_cts::Cts;
use gh_rule110::{compile, decode::find_halt, Options};

fn r110_halts(cts: &Cts, idle: usize, gens: u64) -> Option<u64> {
    let p = compile(cts, &Options { idle_cycles: idle, ..Default::default() }).unwrap();
    find_halt(&p, gens, gens as usize + p.center.len()).map(|h| h.generation)
}

#[test]
fn always_appending_system_never_halts() {
    let cts = Cts::from_strs(&["111111"], "1").unwrap();
    assert_eq!(cts.halts_within(100_000, 0), None);
    assert_eq!(r110_halts(&cts, 0, 60_000), None);
}

#[test]
fn system_that_stops_appending_halts() {
    let cts = Cts::from_strs(&["000000", ""], "1").unwrap();
    assert!(cts.halts_within(100, 0).is_some());
    assert!(r110_halts(&cts, 0, 60_000).is_some());
}

#[test]
fn later_stop_is_signalled_later() {
    let early = Cts::from_strs(&["000000", ""], "1").unwrap();
    let late = Cts::from_strs(&["000000", ""], "111111").unwrap();
    let (e, l) = (r110_halts(&early, 0, 80_000).unwrap(), r110_halts(&late, 0, 150_000).unwrap());
    assert!(l > e, "late stop at {l} should come after early stop at {e}");
}

/// Cook's chaotic example {YYYYYY, ∅, NNNNNN, ∅}: with the paper's spacing it
/// has idle passes, which the construction reports as a halt...
#[test]
fn idle_passes_beyond_the_bound_are_reported() {
    let cts = Cts::from_strs(&["111111", "", "000000", ""], "1").unwrap();
    assert!(cts.halts_within(100_000, 0).is_some());
    assert!(r110_halts(&cts, 0, 100_000).is_some());
}

/// ...and with the spacing scaled for its real idle bound (3) it keeps running.
#[test]
#[ignore = "slow (~20 s): run with --ignored"]
fn chaotic_example_runs_with_correct_bound() {
    let cts = Cts::from_strs(&["111111", "", "000000", ""], "1").unwrap();
    assert_eq!(cts.max_idle_cycles(1_000_000), 3);
    assert_eq!(r110_halts(&cts, 3, 250_000), None);
}
