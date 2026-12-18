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
