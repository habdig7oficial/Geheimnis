//! Reading the cyclic tag tape back out of a Rule 110 evolution.

use crate::pattern::Pattern;
use gh_pass::{Error, Result};

/// Bits read by the emulated cyclic tag system within `gens` generations.
pub fn read_bits(_p: &Pattern, _gens: u64) -> Result<Vec<bool>> {
    Err(Error::new("rule110", "tape decoding not implemented yet"))
}
