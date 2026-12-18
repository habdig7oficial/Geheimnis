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

//! Rule 110 backend.
//!
//! * [`cook`]: Matthew Cook's compiler from a cyclic tag system to a Rule 110
//!   initial state (Cook 2009, "A Concrete View of Rule 110 Computation").
//! * [`automaton`], [`pattern`]: a bit-packed simulator for infinite
//!   `...LLL C RRR...` patterns.
//! * [`catalog`]: glider phase table (Martinez et al.) and a row parser, used
//!   for inspecting evolutions.
//! * [`decode`]: reading results back out of an evolution.

pub mod automaton;
pub mod catalog;
pub mod cook;
pub mod decode;
pub mod pattern;

pub use cook::{compile, CtsToRule110, Options};
pub use pattern::{Pattern, Universe};
