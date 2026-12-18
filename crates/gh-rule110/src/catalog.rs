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

//! Catalog of Rule 110 gliders in phases f_i_1 and a parser that splits a row
//! of cells into ether and named gliders.
//!
//! Data: Martinez, McIntosh, Seck-Tuoh-Mora, Chapa-Vergara, "Determining a
//! regular language by glider-based structures called phases f_i_1 in Rule 110"
//! (arXiv:0706.3348), Appendix A. See `data/phases_f1.txt`.

use crate::automaton::bits_from_str;
use std::sync::OnceLock;

/// The ether in phase f1_1.
pub const ETHER: &str = "11111000100110";

#[derive(Debug, Clone)]
pub struct Glider {
    /// Full name, e.g. `Ebar(C,f3_1)`.
    pub name: String,
    pub bits: Vec<bool>,
}

impl Glider {
    /// Glider family without the phase, e.g. `Ebar` for `Ebar(C,f3_1)`.
    pub fn family(&self) -> &str {
        family(&self.name)
    }
}

pub fn family(name: &str) -> &str {
    name.split('(').next().unwrap()
}

#[derive(Default)]
struct Node {
    next: [Option<u32>; 2],
    /// Catalog index whose string ends here (`usize::MAX` = ether).
    term: Option<usize>,
}

pub struct Catalog {
    pub gliders: Vec<Glider>,
    trie: Vec<Node>,
}

const ETHER_ID: usize = usize::MAX;

impl Catalog {
    pub fn standard() -> &'static Catalog {
        static C: OnceLock<Catalog> = OnceLock::new();
        C.get_or_init(|| Catalog::from_text(include_str!("../data/phases_f1.txt")))
    }

    pub fn from_text(src: &str) -> Self {
        let mut gliders = Vec::new();
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, bits) = line.split_once(' ').expect("catalog line: <name> <bits>");
            if name.starts_with("e(") {
                continue; // the ether is handled specially
            }
            gliders.push(Glider { name: name.to_string(), bits: bits_from_str(bits) });
        }
        let mut c = Catalog { gliders, trie: vec![Node::default()] };
        c.insert(&bits_from_str(ETHER), ETHER_ID);
        for i in 0..c.gliders.len() {
            let bits = c.gliders[i].bits.clone();
            c.insert(&bits, i);
        }
        c
    }

    fn insert(&mut self, bits: &[bool], id: usize) {
        let mut n = 0usize;
        for &b in bits {
            n = match self.trie[n].next[b as usize] {
                Some(m) => m as usize,
                None => {
                    self.trie.push(Node::default());
                    let m = self.trie.len() - 1;
                    self.trie[n].next[b as usize] = Some(m as u32);
                    m
                }
            };
        }
        // Keep the first entry for duplicate strings (some phases coincide).
        self.trie[n].term.get_or_insert(id);
    }

    pub fn get(&self, name: &str) -> Option<&Glider> {
        self.gliders.iter().find(|g| g.name == name)
    }

    /// Split `row` into tokens, using as few gliders as possible and marking
    /// cells that fit nothing as [`TokenKind::Unknown`].
    pub fn parse(&self, row: &[bool]) -> Vec<Token> {
        const UNKNOWN: u64 = 1000;
        let n = row.len();
        let mut best = vec![u64::MAX; n + 1];
        let mut prev: Vec<(usize, TokenKind)> = vec![(0, TokenKind::Unknown); n + 1];
        best[0] = 0;
        for i in 0..n {
            if best[i] == u64::MAX {
                continue;
            }
            let base = best[i];
            // Unknown single cell.
            if base + UNKNOWN < best[i + 1] {
                best[i + 1] = base + UNKNOWN;
                prev[i + 1] = (i, TokenKind::Unknown);
            }
            // Walk the trie.
            let mut node = 0usize;
            let mut j = i;
            while j < n {
                match self.trie[node].next[row[j] as usize] {
                    Some(m) => node = m as usize,
                    None => break,
                }
                j += 1;
                if let Some(id) = self.trie[node].term {
                    let (kind, cost) = if id == ETHER_ID {
                        (TokenKind::Ether, 0)
                    } else {
                        (TokenKind::Glider(id), 1)
                    };
                    if base + cost < best[j] {
                        best[j] = base + cost;
                        prev[j] = (i, kind);
                    }
                }
            }
        }
        let mut toks = Vec::new();
        let mut j = n;
        while j > 0 {
            let (i, kind) = prev[j];
            toks.push(Token { start: i, len: j - i, kind });
            j = i;
        }
        toks.reverse();
        // Merge runs of unknown cells and of ether.
        let mut out: Vec<Token> = Vec::new();
        for t in toks {
            if let Some(last) = out.last_mut() {
                let merge = matches!(
                    (last.kind, t.kind),
                    (TokenKind::Unknown, TokenKind::Unknown) | (TokenKind::Ether, TokenKind::Ether)
                );
                if merge {
                    last.len += t.len;
                    continue;
                }
            }
            out.push(t);
        }
        out
    }

    /// Human-readable rendering of a parse, e.g. `3e C2(A,f1_1) 2e ?0110`.
    pub fn describe(&self, row: &[bool], toks: &[Token]) -> String {
        toks.iter()
            .map(|t| match t.kind {
                TokenKind::Ether => format!("{}e", t.len / ETHER.len()),
                TokenKind::Glider(i) => self.gliders[i].name.clone(),
                TokenKind::Unknown => format!(
                    "?{}",
                    crate::automaton::bits_to_str(&row[t.start..t.start + t.len])
                ),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Ether,
    Glider(usize),
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub len: usize,
    pub kind: TokenKind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_catalog() {
        let c = Catalog::standard();
        assert!(c.gliders.len() > 300);
        assert_eq!(c.get("C2(A,f1_1)").unwrap().bits, bits_from_str("11111000000100110"));
    }

    #[test]
    fn parses_ether_and_glider() {
        let c = Catalog::standard();
        let row = bits_from_str(&format!("{ETHER}{ETHER}11111000000100110{ETHER}"));
        let toks = c.parse(&row);
        assert_eq!(c.describe(&row, &toks), "2e C2(A,f1_1) 1e");
    }
}
