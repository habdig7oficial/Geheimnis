//! Rule 110 backend: simulator, glider catalog, and the cyclic tag system
//! construction of Matthew Cook in the phase coding of Martinez et al.

pub mod automaton;
pub mod catalog;
pub mod decode;
pub mod pattern;
pub mod reference;

pub use pattern::{Pattern, Universe};
