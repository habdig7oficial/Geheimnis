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
