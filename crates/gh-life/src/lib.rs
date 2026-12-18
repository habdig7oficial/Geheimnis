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
pub use circuit::{compile, LifeCircuit, NetlistToLife};
pub use grid::Grid;
