//! The reference construction by Martinez, McIntosh and Seck-Tuoh-Mora (2003),
//! a phase-f_i_1 coding of Matthew Cook's cyclic tag system in Rule 110.
//! See `data/mmst2003.txt` for provenance.

use crate::automaton::bits_from_str;
use crate::pattern::Pattern;

const DATA: &str = include_str!("../data/mmst2003.txt");

/// Look up one named block of the reference file.
pub fn block(name: &str) -> Vec<bool> {
    DATA.lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(' ')))
        .map(bits_from_str)
        .unwrap_or_else(|| panic!("no block {name:?} in reference data"))
}

/// The reference pattern exactly as published: left clock, initial tape "1",
/// and the published appendant block repeated to the right.
pub fn pattern() -> Pattern {
    let mut center = block("left_tail");
    center.extend(block("center"));
    let mut right = block("right_unit");
    right.extend(block("right_ether"));
    Pattern { left: block("left_unit"), center, right }
}
