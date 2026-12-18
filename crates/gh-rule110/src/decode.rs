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

//! Reading results back out of a Rule 110 evolution.
//!
//! Cook's construction signals halting with one specific collision: when no
//! more data is appended to the tape, an ossifier eventually hits tape data and
//! produces an F glider. The cell sequence [`HALT_SIGNATURE`] appears for the
//! first time in that collision (Cook 2009, section 1 and figure 12(z)).

use crate::automaton::bits_from_str;
use crate::pattern::{Pattern, Universe};
use gh_pass::Result;

/// Spatial bit sequence that first appears when the emulated system halts.
pub const HALT_SIGNATURE: &str = "01101001101000";

/// Where and when the halting signature appeared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Halt {
    pub generation: u64,
    /// Cell position relative to the start of the pattern's centre.
    pub position: isize,
}

/// Run `p` for up to `max_gens` generations, watching `view` cells on each side
/// of the centre, and report the first appearance of the halting signature.
pub fn find_halt(p: &Pattern, max_gens: u64, view: usize) -> Option<Halt> {
    let sig = bits_from_str(HALT_SIGNATURE);
    let mut u = Universe::new(p, max_gens, view, view);
    loop {
        if let Some(&pos) = u.find(&sig).first() {
            return Some(Halt { generation: u.generation, position: pos });
        }
        if u.generation == max_gens {
            return None;
        }
        u.step();
    }
}

/// Observation used by [`gh_pass::Ir::interpret`]: `[generation]` if the
/// system halted within `gens` generations, otherwise empty.
pub fn observe(p: &Pattern, gens: u64) -> Result<Vec<u64>> {
    let view = gens as usize + p.center.len();
    Ok(find_halt(p, gens, view).map(|h| vec![h.generation]).unwrap_or_default())
}
