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

//! Differential tests: every compiled circuit, simulated in Life, must give
//! the same truth table as the netlist interpreter.
use gh_life::compile;
use gh_netlist::Netlist;

fn check(src: &str) {
    let n = Netlist::parse(src).unwrap();
    let c = compile(&n).unwrap();
    let k = n.inputs.len();
    for i in 0..1u32 << k {
        let bits: Vec<bool> = (0..k).map(|j| i >> j & 1 == 1).collect();
        assert_eq!(c.run(&bits), n.eval(&bits).unwrap(), "inputs {bits:?} in\n{src}");
    }
}

#[test]
fn wire() { check("input a\nx = buf a\noutput x"); }
#[test]
fn not() { check("input a\nx = not a\noutput x"); }
#[test]
fn and() { check("input a b\nx = and a b\noutput x"); }
#[test]
fn or() { check("input a b\nx = or a b\noutput x"); }
#[test]
fn xor() { check("input a b\nx = xor a b\noutput x"); }
#[test]
fn constants() { check("input a\nx = and a 1\ny = or a 0\nz = and a 0\noutput x y z"); }

#[test]
fn full_adder() { check(include_str!("../../../examples/full-adder.net")); }
#[test]
fn mux() { check(include_str!("../../../examples/mux.net")); }
#[test]
fn majority() { check("input a b c\nm = or (and a b) (and a c) (and b c)\noutput m"); }
#[test]
fn two_bit_adder() {
    check("input a0 a1 b0 b1\ns0 = xor a0 b0\nc0 = and a0 b0\ns1 = xor a1 b1 c0\nc1 = or (and a1 b1) (and c0 (xor a1 b1))\noutput s0 s1 c1");
}

/// Outputs must not change if we keep simulating well past the settle time.
#[test]
fn outputs_are_stable_after_settling() {
    let n = Netlist::parse(include_str!("../../../examples/full-adder.net")).unwrap();
    let c = compile(&n).unwrap();
    for bits in [[true, false, true], [false, true, false]] {
        let mut g = c.grid(&bits);
        g.run(c.settle + 600);
        let late: Vec<bool> = c.probes.iter().map(|p| {
            let mut seen = false;
            for _ in 0..60 { g.step(); seen |= g.count_in(p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1) > 0; }
            seen
        }).collect();
        assert_eq!(late, c.run(&bits));
    }
}

/// Not just the outputs: every internal wire must carry the value of its expression.
#[test]
fn every_wire_of_the_full_adder_is_right() {
    let n = Netlist::parse(include_str!("../../../examples/full-adder.net")).unwrap();
    let c = compile(&n).unwrap();
    for i in 0..8u32 {
        let bits: Vec<bool> = (0..3).map(|j| i >> j & 1 == 1).collect();
        let bad = c.wrong_wires(&bits);
        assert!(bad.is_empty(), "inputs {bits:?}: {} wrong wires, e.g. {:?}", bad.len(), bad.first());
    }
}

/// Random small circuits (fixed seed) against the interpreter.
#[test]
fn random_circuits() {
    let ops = ["and", "or", "xor", "nand", "nor", "xnor"];
    let mut s: u64 = 0x5eed;
    let mut rnd = |n: u64| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (s >> 33) % n };
    for _ in 0..12 {
        let mut src = String::from("input a b c\n");
        let mut names = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        for g in 0..3 {
            let op = ops[rnd(ops.len() as u64) as usize];
            let x = names[rnd(names.len() as u64) as usize].clone();
            let y = names[rnd(names.len() as u64) as usize].clone();
            let lhs = if rnd(3) == 0 { format!("(not {x})") } else { x };
            src.push_str(&format!("g{g} = {op} {lhs} {y}\n"));
            names.push(format!("g{g}"));
        }
        src.push_str("output g2\n");
        check(&src);
    }
}
