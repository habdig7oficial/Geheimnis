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

//! Netlist -> Game of Life synthesis with period-30 glider-stream logic.
//!
//! A signal is a stream of gliders from a Gosper gun: glider present = 1. All
//! streams move down the screen, either south-east (SE) or south-west (SW).
//! The only logic primitive is the crossing `INH(x, y) = x AND NOT y`: an SE
//! stream and a SW stream are timed so that gliders that meet annihilate
//! (measured by `examples/discover.rs`); x carries on as the output and y's
//! leftovers are eaten. With a gun as the constant 1 this is complete:
//! `NOT a = INH(1, a)`, `AND(a, b) = INH(a, NOT b)`, `OR(a, b) = NOT INH(NOT a, b)`.
//! A NOT turns its signal by 90 degrees, so every sub-circuit is built for a
//! requested output direction. Fan-out is handled by rebuilding shared
//! sub-circuits.
//!
//! ## Stream keys
//! An SE gun translated by `(tx, ty)` and pre-evolved `tau` generations emits
//! the stream with key `v = tx - ty`, `theta = tau + 2 (tx + ty) mod 30`; a SW
//! (mirrored) gun has `v = tx + ty`, `theta = tau + 2 (ty - tx) mod 30`. (Moving
//! a gun one cell downstream is the same as running it 4 generations longer.)
//! Equal keys mean identical streams. An SE stream `(v, theta)` and a SW stream
//! `(v', theta')` annihilate glider-for-glider iff
//! `theta' = 16 + theta - 2 (v' - 280) - 2 v (mod 30)`.

use crate::cells::{Cells, Orient};
use crate::gadgets;
use crate::grid::Grid;
use gh_netlist::Expr;
use std::sync::OnceLock;

const PERIOD: i64 = 30;
/// Vanishing crossing measured by `examples/discover.rs` (SE gun at the
/// origin with tau 0, SW gun at (250, 30) with tau 6).
const VANISH_V: i64 = 280;
const VANISH_THETA: i64 = 16;
/// Half-width of a glider lane, in cells.
const LANE: i64 = 5;
/// Clearance between unrelated parts.
const MARGIN: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    SE,
    SW,
}

impl Dir {
    pub fn perp(self) -> Dir {
        match self {
            Dir::SE => Dir::SW,
            Dir::SW => Dir::SE,
        }
    }
    fn orient(self) -> Orient {
        match self {
            Dir::SE => Orient::IDENTITY,
            Dir::SW => Orient::FLIP_X,
        }
    }
    /// Constant lane coordinate of a point.
    fn lane(self, (x, y): (i64, i64)) -> i64 {
        match self {
            Dir::SE => x - y,
            Dir::SW => x + y,
        }
    }
    /// Coordinate along the direction of motion.
    fn along(self, (x, y): (i64, i64)) -> i64 {
        match self {
            Dir::SE => x + y,
            Dir::SW => y - x,
        }
    }
    /// Geometric lane of the stream with key `v`.
    fn lane_line(self, v: i64) -> i64 {
        match self {
            Dir::SE => 13 + v,
            Dir::SW => v - 13,
        }
    }
    /// Key `v` of the stream whose lane passes through `p`.
    fn key_through(self, p: (i64, i64)) -> i64 {
        match self {
            Dir::SE => self.lane(p) - 13,
            Dir::SW => self.lane(p) + 13,
        }
    }
    /// Point with the given lane and along coordinates (rounded).
    fn point(self, lane: i64, along: i64) -> (i64, i64) {
        match self {
            Dir::SE => ((along + lane).div_euclid(2), (along - lane).div_euclid(2)),
            Dir::SW => ((lane - along).div_euclid(2), (lane + along).div_euclid(2)),
        }
    }
    /// Translation that moves lane by `dl` and along by `da` (`dl ≡ da mod 2`).
    fn translation(self, dl: i64, da: i64) -> (i64, i64) {
        debug_assert_eq!((dl - da).rem_euclid(2), 0);
        match self {
            Dir::SE => ((da + dl) / 2, (da - dl) / 2),
            Dir::SW => ((dl - da) / 2, (dl + da) / 2),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl Rect {
    fn new(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
        Rect { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
    }
    pub fn union_rect(self, o: Rect) -> Rect {
        self.union(o)
    }
    fn union(self, o: Rect) -> Rect {
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    fn overlaps(self, o: Rect, margin: i64) -> bool {
        self.x0 - margin <= o.x1 && o.x0 - margin <= self.x1 && self.y0 - margin <= o.y1 && o.y0 - margin <= self.y1
    }
    fn shift(self, dx: i64, dy: i64) -> Rect {
        Rect { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy }
    }
    pub fn height(self) -> i64 {
        self.y1 - self.y0 + 1
    }
}

/// A straight piece of glider lane.
#[derive(Debug, Clone, Copy)]
struct Seg {
    dir: Dir,
    lane: i64,
    from: i64,
    to: i64,
}

impl Seg {
    fn bbox(&self) -> Rect {
        let (a, b) = (self.dir.point(self.lane, self.from), self.dir.point(self.lane, self.to));
        Rect::new(a.0, a.1, b.0, b.1).union(Rect::new(a.0 - LANE, a.1 - LANE, b.0 + LANE, b.1 + LANE))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Gosper gun firing `dir`, translated by `(x, y)`, pre-evolved `tau` generations.
    Gun { dir: Dir, x: i64, y: i64, tau: i64 },
    /// Eater 1 absorbing a `dir` stream.
    Eater { dir: Dir, x: i64, y: i64 },
    /// Eater that is present when circuit input `input` is 0 (it blocks that input's gun).
    Switch { input: usize, dir: Dir, x: i64, y: i64 },
}

impl Part {
    fn shift(&self, dx: i64, dy: i64, dtau: i64) -> Part {
        match *self {
            Part::Gun { dir, x, y, tau } => Part::Gun { dir, x: x + dx, y: y + dy, tau: (tau + dtau).rem_euclid(PERIOD) },
            Part::Eater { dir, x, y } => Part::Eater { dir, x: x + dx, y: y + dy },
            Part::Switch { input, dir, x, y } => Part::Switch { input, dir, x: x + dx, y: y + dy },
        }
    }
}

/// Gosper gun cells after `tau` generations of running alone.
fn gun_cells(tau: i64) -> &'static Cells {
    static CACHE: OnceLock<Vec<Cells>> = OnceLock::new();
    &CACHE.get_or_init(|| {
        let mut g = Grid::around(&gadgets::gosper_gun(), 40);
        (0..PERIOD)
            .map(|_| {
                let c = g.cells();
                g.step();
                c
            })
            .collect()
    })[tau.rem_euclid(PERIOD) as usize]
}

/// Cells of a part.
pub fn part_cells(p: &Part) -> Cells {
    match *p {
        Part::Gun { dir, x, y, tau } => gun_cells(tau).transform(dir.orient()).translate(x, y),
        Part::Eater { dir, x, y } | Part::Switch { dir, x, y, .. } => {
            gadgets::eater1().transform(dir.orient()).translate(x, y)
        }
    }
}

/// Eater placement absorbing the `dir` stream with key `v`, around `along`.
fn eater_for(dir: Dir, v: i64, along: i64) -> (i64, i64) {
    // SE: eater 1 (unrotated) with top-left (x, y), x - y = 14 + v (found by
    // examples/eater.rs); SW is the mirror image.
    let lane = match dir {
        Dir::SE => 14 + v,
        Dir::SW => v - 14,
    };
    let along = if (along - lane).rem_euclid(2) == 0 { along } else { along + 1 };
    dir.point(lane, along)
}

/// Where an input's switch eater sits relative to its gun (see
/// [`Built::input`]): how [`crate::LifeCircuit::injections`] pairs them.
pub fn switch_offset(dir: Dir) -> (i64, i64) {
    eater_for(dir, 0, 74)
}

/// Along-the-stream coordinate of a point for a `dir` stream.
pub fn along(dir: Dir, p: (i64, i64)) -> i64 {
    dir.along(p)
}

fn eater_rect(dir: Dir, (x, y): (i64, i64)) -> Rect {
    match dir {
        Dir::SE => Rect::new(x, y, x + 3, y + 3),
        Dir::SW => Rect::new(x - 3, y, x, y + 3),
    }
}

/// Something a sub-circuit occupies: a gadget's box or a stretch of glider lane.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Rect(Rect),
    Seg(Seg),
}

impl Seg {
    fn shift(self, tx: i64, ty: i64) -> Seg {
        let da = self.dir.along((tx, ty));
        Seg { dir: self.dir, lane: self.lane + self.dir.lane((tx, ty)), from: self.from + da, to: self.to + da }
    }

    /// x-range of the segment's centre line.
    fn x_range(&self) -> (i64, i64) {
        let (a, b) = (self.dir.point(self.lane, self.from).0, self.dir.point(self.lane, self.to).0);
        (a.min(b), a.max(b))
    }

    /// Does the lane (with its width) come within `margin` of `r`? Exact.
    fn hits_rect(&self, r: Rect, margin: i64) -> bool {
        let m = LANE + margin;
        let (x0, x1) = self.x_range();
        // Points on the centre line: SE y = x - lane, SW y = lane - x.
        let (lo, hi) = match self.dir {
            Dir::SE => ((r.y0 - m) + self.lane, (r.y1 + m) + self.lane),
            Dir::SW => (self.lane - (r.y1 + m), self.lane - (r.y0 - m)),
        };
        let lo = lo.max(r.x0 - m).max(x0);
        let hi = hi.min(r.x1 + m).min(x1);
        lo <= hi
    }
}

/// Would these two shapes interfere?
fn conflict(a: &Shape, b: &Shape) -> bool {
    match (a, b) {
        (Shape::Rect(r), Shape::Rect(q)) => r.overlaps(*q, MARGIN),
        (Shape::Seg(s), Shape::Rect(r)) | (Shape::Rect(r), Shape::Seg(s)) => s.hits_rect(*r, MARGIN),
        (Shape::Seg(s), Shape::Seg(t)) => {
            let reach = 2 * (LANE + MARGIN);
            if s.dir == t.dir {
                // Pieces of the same stream may meet end to end.
                if (s.lane - t.lane).abs() <= 1 {
                    return false;
                }
                (s.lane - t.lane).abs() <= reach && s.from <= t.to + reach && t.from <= s.to + reach
            } else {
                let (se, sw) = if s.dir == Dir::SE { (s, t) } else { (t, s) };
                // Lanes x - y = se.lane and x + y = sw.lane meet where
                // SE along = sw.lane and SW along = -se.lane.
                let (a_se, a_sw) = (sw.lane, -se.lane);
                a_se >= se.from - reach && a_se <= se.to + reach && a_sw >= sw.from - reach && a_sw <= sw.to + reach
            }
        }
    }
}

fn any_conflict(a: &[Shape], b: &[Shape]) -> bool {
    a.iter().any(|x| b.iter().any(|y| conflict(x, y)))
}

/// A placed sub-circuit whose output is one glider stream.
#[derive(Debug, Clone)]
pub struct Built {
    pub parts: Vec<Part>,
    /// For each part, the label of the signal it was placed for (see [`build_labeled`]).
    pub tags: Vec<Option<u32>>,
    shapes: Vec<Shape>,
    /// Every intermediate signal: the expression it carries and where to see it.
    pub wires: Vec<Wire>,
    pub dir: Dir,
    pub v: i64,
    pub theta: i64,
    /// Along-coordinate after which the output stream is clear of the sub-circuit.
    pub port: i64,
    pub bbox: Rect,
}

impl Built {
    fn translate(&self, tx: i64, ty: i64, dtau: i64) -> Built {
        let da = self.dir.along((tx, ty));
        Built {
            parts: self.parts.iter().map(|p| p.shift(tx, ty, dtau)).collect(),
            tags: self.tags.clone(),
            shapes: self
                .shapes
                .iter()
                .map(|s| match *s {
                    Shape::Rect(r) => Shape::Rect(r.shift(tx, ty)),
                    Shape::Seg(g) => Shape::Seg(g.shift(tx, ty)),
                })
                .collect(),
            wires: self.wires.iter().map(|w| Wire { expr: w.expr.clone(), rect: w.rect.shift(tx, ty) }).collect(),
            dir: self.dir,
            v: self.v + self.dir.lane((tx, ty)),
            theta: (self.theta + dtau + 2 * da).rem_euclid(PERIOD),
            port: self.port + da,
            bbox: self.bbox.shift(tx, ty),
        }
    }

    /// Where this sub-circuit's output can be watched (just past the port).
    fn port_rect(&self) -> Rect {
        self.out_seg(self.port + 2, self.port + 14).bbox()
    }

    /// Translate (without time shift) so the bounding box's top-left is `(x, y)`.
    pub fn translate_to(&self, x: i64, y: i64) -> Built {
        self.translate(x - self.bbox.x0, y - self.bbox.y0, 0)
    }

    fn out_seg(&self, from: i64, to: i64) -> Seg {
        Seg { dir: self.dir, lane: self.dir.lane_line(self.v), from, to }
    }

    /// A gun at the origin firing `dir`.
    fn gun(dir: Dir) -> Built {
        let bbox = match dir {
            Dir::SE => Rect::new(-2, -2, 40, 24),
            Dir::SW => Rect::new(-40, -2, 2, 24),
        };
        let mut b = Built { parts: vec![Part::Gun { dir, x: 0, y: 0, tau: 0 }], tags: vec![None], shapes: vec![], wires: vec![], dir, v: 0, theta: 0, port: 53, bbox };
        b.shapes = vec![Shape::Rect(bbox), Shape::Seg(b.out_seg(45, 53))];
        b
    }

    /// A gun for circuit input `input`, with a switch eater right in front of it.
    fn input(input: usize, dir: Dir) -> Built {
        let mut b = Built::gun(dir);
        let (x, y) = eater_for(dir, 0, 74);
        let r = eater_rect(dir, (x, y));
        b.parts.push(Part::Switch { input, dir, x, y });
        b.tags.push(None);
        b.bbox = b.bbox.union(r);
        b.port = 90;
        b.shapes = vec![Shape::Rect(b.bbox), Shape::Seg(b.out_seg(45, 90))];
        b
    }

    pub fn cells(&self, inputs: &[bool]) -> Cells {
        let mut c = Cells::new();
        for p in &self.parts {
            if let Part::Switch { input, .. } = p {
                if inputs[*input] {
                    continue;
                }
            }
            c.union_with(&part_cells(p));
        }
        c
    }
}

/// Probe box on a finished output stream and the eater that ends the stream.
pub fn eater_for_output(b: &Built) -> (Rect, Part, Rect) {
    let seg = b.out_seg(b.port + 20, b.port + 40);
    let probe = seg.bbox();
    let e = eater_for(b.dir, b.v, b.port + 70);
    (probe, Part::Eater { dir: b.dir, x: e.0, y: e.1 }, eater_rect(b.dir, e))
}

/// `x AND NOT y`: `x` keeps going (direction `x.dir`), `y` must be perpendicular.
fn inh(x: Built, y: Built) -> Built {
    assert_eq!(y.dir, x.dir.perp());
    let (d, e) = (x.dir, y.dir);
    let x_lane = d.lane_line(x.v);
    for k in (24..6000).step_by(2) {
        // P must lie exactly on x's lane (along ≡ lane mod 2), otherwise the
        // required partner key falls in the other crossing family.
        let a_p = x.port + k + (x.port + k - x_lane).rem_euclid(2);
        let p = d.point(x_lane, a_p);
        debug_assert_eq!(d.lane(p), x_lane);
        let v_req = e.key_through(p);
        let theta_req = match d {
            // x is SE, y is SW
            Dir::SE => VANISH_THETA + x.theta - 2 * (v_req - VANISH_V) - 2 * x.v,
            // x is SW, y is SE
            Dir::SW => x.theta - VANISH_THETA + 2 * (x.v - VANISH_V) + 2 * v_req,
        }
        .rem_euclid(PERIOD);
        let a_p_y = e.along(p);
        let x_seg = Shape::Seg(Seg { dir: d, lane: x_lane, from: x.port, to: a_p + 24 });
        // A stream necessarily touches its own source near the port, so check
        // its clearance from the sub-circuit only from a lane-width further on.
        let clear = 4 * (LANE + MARGIN) + 2; // along units: 2 per diagonal cell
        let x_seg_far = Shape::Seg(Seg { dir: d, lane: x_lane, from: x.port + clear, to: a_p + 24 });
        if any_conflict(&[x_seg_far], &x.shapes) {
            continue;
        }
        let eat_at = a_p_y + 64;
        for g in (24..=k + 1200).step_by(2) {
            let dl = v_req - y.v;
            let mut da = a_p_y - g - y.port;
            if (da - dl).rem_euclid(2) != 0 {
                da -= 1;
            }
            let dtau = (theta_req - y.theta - 2 * da).rem_euclid(PERIOD);
            let (tx, ty) = e.translation(dl, da);
            let y2 = y.translate(tx, ty, dtau);
            debug_assert_eq!((y2.v, y2.theta), (v_req, theta_req));
            let eater = eater_for(e, y2.v, eat_at);
            let erect = Shape::Rect(eater_rect(e, eater));
            let y_seg = Shape::Seg(Seg { dir: e, lane: e.lane_line(y2.v), from: y2.port, to: eat_at + 4 });
            let y_seg_far = Shape::Seg(Seg { dir: e, lane: e.lane_line(y2.v), from: y2.port + clear, to: eat_at + 4 });
            let all = x.bbox.union(y2.bbox);
            let reach = (all.x1 - all.x0) + (all.y1 - all.y0);
            let out_seg = Shape::Seg(Seg { dir: d, lane: x_lane, from: a_p + 24, to: a_p + 2 * reach + 100 });
            // x_seg and y_seg are meant to cross at P; every other pair must be clear.
            let clash = any_conflict(&[y_seg_far], &y2.shapes)
                || any_conflict(&[x_seg], &y2.shapes)
                || any_conflict(&[y_seg, erect], &x.shapes)
                || any_conflict(&[out_seg], &y2.shapes)
                || any_conflict(&[out_seg], &x.shapes)
                || any_conflict(&[out_seg], &[erect])
                || any_conflict(&x.shapes, &y2.shapes);
            if clash {
                continue;
            }
            let mut parts = x.parts.clone();
            parts.extend(y2.parts.iter().cloned());
            parts.push(Part::Eater { dir: e, x: eater.0, y: eater.1 });
            let mut tags = x.tags.clone();
            tags.extend(y2.tags.iter().copied());
            tags.push(None);
            let mut shapes = x.shapes.clone();
            shapes.extend(y2.shapes.iter().copied());
            let mut wires = x.wires.clone();
            wires.extend(y2.wires.iter().cloned());
            shapes.extend([x_seg, y_seg, erect]);
            let bbox = [x_seg, y_seg, erect].iter().fold(all, |b, s| match s {
                Shape::Rect(r) => b.union(*r),
                Shape::Seg(g) => b.union(g.bbox()),
            });
            return Built { parts, tags, shapes, wires, dir: d, v: x.v, theta: x.theta, port: a_p + 24, bbox };
        }
    }
    panic!("could not place a crossing");
}

/// A signal of the circuit: the expression it carries and a box on its lane.
#[derive(Debug, Clone)]
pub struct Wire {
    pub expr: Expr,
    pub rect: Rect,
}

/// Build `e` with its output stream travelling in direction `d`; `None` means
/// the signal is constantly 0 (no stream at all).
pub fn build(e: &Expr, d: Dir) -> Option<Built> {
    build_labeled(e, d, &|_| None)
}

/// Like [`build`], tagging parts: `label(e)` names the signal `e` carries (or
/// `None` for an intermediate expression). Each part is tagged with the
/// innermost labelled expression it was placed for.
pub fn build_labeled(e: &Expr, d: Dir, label: &dyn Fn(&Expr) -> Option<u32>) -> Option<Built> {
    let mut b = build_node(e, d, label)?;
    if let Some(l) = label(e) {
        for t in b.tags.iter_mut().filter(|t| t.is_none()) {
            *t = Some(l);
        }
    }
    let rect = b.port_rect();
    b.wires.push(Wire { expr: e.clone(), rect });
    Some(b)
}

fn build_node(e: &Expr, d: Dir, label: &dyn Fn(&Expr) -> Option<u32>) -> Option<Built> {
    let build = |e: &Expr, d: Dir| build_labeled(e, d, label);
    use std::rc::Rc;
    let not = |a: &Rc<Expr>| Rc::new(Expr::Not(a.clone()));
    match e {
        Expr::Const(true) => Some(Built::gun(d)),
        Expr::Const(false) => None,
        Expr::Input(i) => Some(Built::input(*i, d)),
        Expr::Not(a) => match &**a {
            Expr::Not(b) => build(b, d),
            _ => match build(a, d.perp()) {
                Some(y) => Some(inh(Built::gun(d), y)),
                None => Some(Built::gun(d)),
            },
        },
        Expr::And(a, b) => inh_opt(build(a, d), build(&Expr::Not(b.clone()), d.perp())),
        Expr::Or(a, b) => {
            // OR(a, b) = NOT (NOT a AND NOT b) = NOT INH(NOT a, b)
            let x = build(&Expr::Not(a.clone()), d.perp());
            let y = build(b, d);
            match inh_opt(x, y) {
                Some(z) => Some(inh(Built::gun(d), z)),
                None => Some(Built::gun(d)),
            }
        }
        Expr::Xor(a, b) => {
            // XOR(a, b) = OR(INH(a, b), INH(b, a)); build both halves explicitly.
            let p = Rc::new(Expr::And(a.clone(), not(b)));
            let q = Rc::new(Expr::And(b.clone(), not(a)));
            build(&Expr::Or(p, q), d)
        }
    }
}

fn inh_opt(x: Option<Built>, y: Option<Built>) -> Option<Built> {
    match (x, y) {
        (None, _) => None,
        (Some(x), None) => Some(x),
        (Some(x), Some(y)) => Some(inh(x, y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_translated_guns() {
        let g = Built::gun(Dir::SE).translate(5, 2, 3);
        assert_eq!((g.v, g.theta), (3, (3 + 14i64).rem_euclid(30)));
        // Moving a gun 1 cell downstream equals running it 4 generations longer.
        let a = Built::gun(Dir::SE).translate(1, 1, 0);
        let b = Built::gun(Dir::SE).translate(0, 0, 4);
        assert_eq!((a.v, a.theta), (b.v, b.theta));
        let g = Built::gun(Dir::SW).translate(250, 30, 6);
        assert_eq!((g.v, g.theta), (VANISH_V, VANISH_THETA));
    }
}
