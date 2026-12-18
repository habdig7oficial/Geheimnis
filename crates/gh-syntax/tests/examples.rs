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

//! Runs every program in examples/lisp:
//! - its parse tree must match tests/snapshots/<name>.tree (run with
//!   `UPDATE_SNAPSHOTS=1` to accept changes after editing the grammar);
//! - printing it and parsing again must give the same tree;
//! - each `;; expect: <inputs> => <output>` comment must hold;
//! - programs whose inputs are all bits also compile to a circuit that
//!   agrees with the interpreter on every input.

use std::path::{Path, PathBuf};

fn examples() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lisp");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lisp"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    files
}

fn load(path: &Path) -> (String, gh_syntax::Program) {
    let text = std::fs::read_to_string(path).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let p = gh_syntax::load(&name, &text).unwrap_or_else(|d| panic!("{}", d.render(false)));
    (text, p)
}

#[test]
fn parse_trees_match_snapshots() {
    let snap_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some();
    let mut stale = Vec::new();
    for path in examples() {
        let (_, p) = load(&path);
        let snap = snap_dir.join(path.with_extension("tree").file_name().unwrap());
        let tree = p.tree();
        if update {
            std::fs::write(&snap, &tree).unwrap();
        } else if std::fs::read_to_string(&snap).ok().as_deref() != Some(tree.as_str()) {
            stale.push(format!("{}\n--- got ---\n{tree}", snap.display()));
        }
    }
    assert!(stale.is_empty(), "parse trees changed (rerun with UPDATE_SNAPSHOTS=1 if intended):\n{}", stale.join("\n"));
}

#[test]
fn printing_then_parsing_gives_the_same_tree() {
    for path in examples() {
        let (_, p) = load(&path);
        let printed = p.to_string();
        let again = gh_syntax::load("printed", &printed).unwrap_or_else(|d| panic!("{}\n{printed}", d.render(false)));
        assert_eq!(again.tree(), p.tree(), "{}", path.display());
    }
}

#[test]
fn expectations_hold() {
    let mut checked = 0;
    for path in examples() {
        let (text, p) = load(&path);
        for line in text.lines().filter_map(|l| l.trim().strip_prefix(";; expect:")) {
            let (inputs, want) = line.split_once("=>").expect("expect: <inputs> => <output>");
            let inputs: Vec<gh_syntax::Arg> = inputs.split_whitespace().map(|n| n.parse().unwrap()).collect();
            let got = p.run(&inputs, 100_000_000).unwrap_or_else(|d| panic!("{}", d.render(false)));
            assert_eq!(got.to_string(), want.trim(), "{}: {inputs:?}", path.display());
            checked += 1;
        }
    }
    assert!(checked >= 5);
}

#[test]
fn circuit_examples_compile_and_agree() {
    let mut compiled = 0;
    for path in examples() {
        let (text, p) = load(&path);
        if !text.contains("(declare (outputs") {
            continue;
        }
        let n = p.to_netlist(gh_syntax::circuit::FUEL).unwrap_or_else(|d| panic!("{}", d.render(false)));
        let k = n.inputs.len();
        for v in 0..1u32 << k {
            let bits: Vec<bool> = (0..k).map(|i| v >> (k - 1 - i) & 1 == 1).collect();
            let args: Vec<gh_syntax::Arg> = bits.iter().map(|&b| gh_syntax::Arg::Bool(b)).collect();
            let want: Vec<bool> = p.run(&args, 10_000_000).unwrap().observe().unwrap().iter().map(|&x| x == 1).collect();
            assert_eq!(n.eval(&bits).unwrap(), want, "{} on {bits:?}", path.display());
        }
        compiled += 1;
    }
    assert!(compiled >= 3);
}
