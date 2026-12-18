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

//! Cyclic tag system IR.
//!
//! A cyclic tag system has a list of appendants `a_0 .. a_{p-1}` (binary words,
//! possibly empty) and a binary tape. At step `k` the head bit is deleted; if it
//! was `1`, appendant `a_{k mod p}` is appended to the tape. The counter `k`
//! advances on every step, whatever the bit. The system halts when the tape is
//! empty.
//!
//! Text syntax (see [`Cts::parse`]):
//! ```text
//! appendants: 1 | 101 | 1 | 101 | 1 | -
//! tape: 1
//! ```
//! `-` (or nothing between bars) is the empty appendant; `#` starts a comment.

use gh_pass::{Error, Ir, Observation, Result};
use std::collections::VecDeque;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cts {
    pub appendants: Vec<Vec<bool>>,
    pub tape: Vec<bool>,
}

/// One step of a run: which appendant was active and what bit was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub appendant: usize,
    pub read: bool,
}

/// Lazily evaluated run of a CTS.
pub struct Run<'a> {
    cts: &'a Cts,
    tape: VecDeque<bool>,
    k: usize,
}

impl Run<'_> {
    pub fn tape(&self) -> &VecDeque<bool> {
        &self.tape
    }
    /// Index of the appendant that the *next* step will use.
    pub fn phase(&self) -> usize {
        self.k % self.cts.appendants.len()
    }
}

impl Iterator for Run<'_> {
    type Item = Step;
    fn next(&mut self) -> Option<Step> {
        let read = self.tape.pop_front()?;
        let appendant = self.phase();
        if read {
            self.tape.extend(self.cts.appendants[appendant].iter().copied());
        }
        self.k += 1;
        Some(Step { appendant, read })
    }
}

pub fn bits_to_string(bits: impl IntoIterator<Item = bool>) -> String {
    bits.into_iter().map(|b| if b { '1' } else { '0' }).collect()
}

fn parse_bits(s: &str, what: &str) -> Result<Vec<bool>> {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '0' => Ok(false),
            '1' => Ok(true),
            _ => Err(Error::new("cts", format!("bad bit {c:?} in {what}"))),
        })
        .collect()
}

impl Cts {
    pub fn new(appendants: Vec<Vec<bool>>, tape: Vec<bool>) -> Self {
        Self { appendants, tape }
    }

    /// Convenience constructor from strings like `["1", "101", ""]`, `"1"`.
    pub fn from_strs(appendants: &[&str], tape: &str) -> Result<Self> {
        Ok(Self {
            appendants: appendants.iter().map(|a| parse_bits(a, "appendant")).collect::<Result<_>>()?,
            tape: parse_bits(tape, "tape")?,
        })
    }

    pub fn parse(src: &str) -> Result<Self> {
        let mut appendants = None;
        let mut tape = None;
        for line in src.lines() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let (key, val) = line
                .split_once(':')
                .ok_or_else(|| Error::new("cts", format!("expected `key: value`, got {line:?}")))?;
            match key.trim() {
                "appendants" => {
                    appendants = Some(
                        val.split('|')
                            .map(|a| {
                                let a = a.trim();
                                if a == "-" { Ok(vec![]) } else { parse_bits(a, "appendant") }
                            })
                            .collect::<Result<Vec<_>>>()?,
                    )
                }
                "tape" => tape = Some(parse_bits(val, "tape")?),
                k => return Err(Error::new("cts", format!("unknown key {k:?}"))),
            }
        }
        let cts = Self {
            appendants: appendants.ok_or_else(|| Error::new("cts", "missing `appendants:`"))?,
            tape: tape.ok_or_else(|| Error::new("cts", "missing `tape:`"))?,
        };
        cts.verify()?;
        Ok(cts)
    }

    /// Longest run of complete passes through the appendant list in which
    /// nothing was appended, observed over at most `steps` steps (or until halt).
    pub fn max_idle_cycles(&self, steps: usize) -> usize {
        let p = self.appendants.len();
        let (mut best, mut cur, mut appended) = (0, 0, false);
        for (k, s) in self.run().take(steps).enumerate() {
            appended |= s.read && !self.appendants[s.appendant].is_empty();
            if (k + 1) % p == 0 {
                if appended {
                    cur = 0;
                } else {
                    cur += 1;
                    best = best.max(cur);
                }
                appended = false;
            }
        }
        best
    }

    /// Halting in the sense used by Cook's Rule 110 construction: the tape
    /// empties, or more than `idle_bound` consecutive passes through the
    /// appendant list append nothing. Returns the step at which that happens
    /// (within `steps`).
    pub fn halts_within(&self, steps: usize, idle_bound: usize) -> Option<usize> {
        let p = self.appendants.len();
        let (mut idle, mut appended) = (0, false);
        let mut run = self.run();
        for k in 0..steps {
            let s = run.next()?.clone();
            appended |= s.read && !self.appendants[s.appendant].is_empty();
            if (k + 1) % p == 0 {
                idle = if appended { 0 } else { idle + 1 };
                if idle > idle_bound {
                    return Some(k + 1);
                }
                appended = false;
            }
            if run.tape().is_empty() {
                return Some(k + 1);
            }
        }
        None
    }

    pub fn run(&self) -> Run<'_> {
        Run { cts: self, tape: self.tape.iter().copied().collect(), k: 0 }
    }
}

impl fmt::Display for Cts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let apps: Vec<String> = self
            .appendants
            .iter()
            .map(|a| if a.is_empty() { "-".into() } else { bits_to_string(a.iter().copied()) })
            .collect();
        writeln!(f, "appendants: {}", apps.join(" | "))?;
        writeln!(f, "tape: {}", bits_to_string(self.tape.iter().copied()))
    }
}

impl Ir for Cts {
    const NAME: &'static str = "cts";

    fn verify(&self) -> Result<()> {
        if self.appendants.is_empty() {
            return Err(Error::new("cts", "a cyclic tag system needs at least one appendant"));
        }
        Ok(())
    }

    fn pretty(&self) -> String {
        self.to_string()
    }

    /// Observation: the sequence of bits read from the tape (at most `fuel` of them).
    /// Input is prepended to the initial tape.
    fn interpret(&self, input: &[u64], fuel: u64) -> Result<Observation> {
        let mut cts = self.clone();
        cts.tape.splice(0..0, input.iter().map(|&b| b != 0));
        Ok(cts.run().take(fuel as usize).map(|s| s.read as u64).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_roundtrip() {
        let src = "appendants: 1 | 101 | - # comment\ntape: 1\n";
        let c = Cts::parse(src).unwrap();
        assert_eq!(c, Cts::from_strs(&["1", "101", ""], "1").unwrap());
        assert_eq!(Cts::parse(&c.pretty()).unwrap(), c);
    }

    #[test]
    fn runs_classic_example() {
        // Wikipedia's example: appendants (011, 10, 101), tape 1.
        let c = Cts::from_strs(&["011", "10", "101"], "1").unwrap();
        let mut run = c.run();
        let tapes: Vec<String> = (0..6)
            .map(|_| {
                run.next();
                bits_to_string(run.tape().iter().copied())
            })
            .collect();
        assert_eq!(tapes, ["011", "11", "1101", "101011", "0101110", "101110"]);
    }

    #[test]
    fn idle_cycles() {
        let c = Cts::from_strs(&["111111", "", "000000", ""], "1").unwrap();
        assert_eq!(c.max_idle_cycles(200_000), 3);
        assert_eq!(Cts::from_strs(&["111111"], "1").unwrap().max_idle_cycles(1000), 0);
    }

    #[test]
    fn halts_on_empty_tape() {
        let c = Cts::from_strs(&["0"], "1").unwrap();
        assert_eq!(c.interpret(&[], 100).unwrap(), vec![1, 0]);
    }

    #[test]
    fn rejects_no_appendants() {
        assert!(Cts::parse("appendants:\ntape: 1").is_err() || Cts::new(vec![], vec![]).verify().is_err());
    }
}
