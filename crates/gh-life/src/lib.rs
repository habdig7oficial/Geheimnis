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

//! Game of Life backend: netlist -> glider-stream logic circuits.
//!
//! * [`grid`], [`cells`]: bit-packed Life simulator, RLE, transforms.
//! * [`gadgets`]: gun, eater, glider.
//! * [`synth`]: the circuit synthesizer (see its module docs).
//! * [`circuit`]: the compiled-circuit IR and the netlist -> Life pass.

pub mod cells;
pub mod circuit;
pub mod gadgets;
pub mod grid;
pub mod synth;

pub use cells::{Cells, Orient};
pub use circuit::{compile, compile_labeled, part_rect, Injection, LifeCircuit, LiveRun, NetlistToLife};
pub use grid::Grid;
