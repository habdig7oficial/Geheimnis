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
