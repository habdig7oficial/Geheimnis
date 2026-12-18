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

//! Basic Life objects. Their behaviour (period, firing direction, clean
//! absorption) is checked by tests rather than taken on trust.

use crate::cells::Cells;

pub const GLIDER_SE: &str = "bo$2bo$3o!";
pub const GOSPER_GUN: &str = "24bo$22bobo$12b2o6b2o12b2o$11bo3bo4b2o12b2o$2o8bo5bo3b2o$2o8bo3bob2o4bobo$10bo5bo7bo$11bo3bo$12b2o!";
pub const EATER1: &str = "2o$obo$2bo$2b2o!";

pub fn glider() -> Cells {
    Cells::from_rle(GLIDER_SE).unwrap()
}
pub fn gosper_gun() -> Cells {
    Cells::from_rle(GOSPER_GUN).unwrap()
}
pub fn eater1() -> Cells {
    Cells::from_rle(EATER1).unwrap()
}
