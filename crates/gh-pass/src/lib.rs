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

//! Pass framework shared by every IR in the pipeline.
//!
//! Each IR implements [`Ir`] (verify + pretty-print + interpret), and each
//! lowering implements [`Pass`]. Passes compose with [`Pass::then`], so the
//! driver can assemble a pipeline per target.

use std::fmt;

/// Compiler error carrying the stage where it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub stage: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(stage: &'static str, message: impl Into<String>) -> Self {
        Self { stage, message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.stage, self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Shared state passed through the pipeline.
#[derive(Debug, Default)]
pub struct Ctx {
    /// Stage names whose IR should be dumped (`--emit-ir=<stage>`).
    pub emit_ir: Vec<String>,
    /// Collected dumps: (stage name, pretty-printed IR).
    pub dumps: Vec<(String, String)>,
}

impl Ctx {
    pub fn wants_dump(&self, stage: &str) -> bool {
        self.emit_ir.iter().any(|s| s == stage || s == "all")
    }
}

/// Observable result of running a program on some IR's interpreter.
/// All interpreters must agree on this for the same program (differential testing).
pub type Observation = Vec<u64>;

/// Every intermediate representation implements this.
pub trait Ir: Sized {
    /// Short stage name used by `--emit-ir`, e.g. "core", "machine", "cts".
    const NAME: &'static str;

    /// Check internal invariants (well-formedness).
    fn verify(&self) -> Result<()>;

    /// Human-readable dump.
    fn pretty(&self) -> String;

    /// Reference interpreter. `fuel` bounds the number of steps.
    fn interpret(&self, input: &[u64], fuel: u64) -> Result<Observation>;
}

/// A lowering from one IR to another.
pub trait Pass {
    type In: Ir;
    type Out: Ir;

    fn name(&self) -> &'static str;

    fn run(&self, input: Self::In, ctx: &mut Ctx) -> Result<Self::Out>;

    /// Compose two passes into one.
    fn then<P>(self, next: P) -> Then<Self, P>
    where
        Self: Sized,
        P: Pass<In = Self::Out>,
    {
        Then(self, next)
    }
}

/// Sequential composition of two passes.
pub struct Then<A, B>(pub A, pub B);

impl<A, B> Pass for Then<A, B>
where
    A: Pass,
    B: Pass<In = A::Out>,
{
    type In = A::In;
    type Out = B::Out;

    fn name(&self) -> &'static str {
        "then"
    }

    fn run(&self, input: A::In, ctx: &mut Ctx) -> Result<B::Out> {
        let mid = run_checked(&self.0, input, ctx)?;
        run_checked(&self.1, mid, ctx)
    }
}

/// Run a pass, verify its output, and record a dump if requested.
pub fn run_checked<P: Pass>(pass: &P, input: P::In, ctx: &mut Ctx) -> Result<P::Out> {
    let out = pass.run(input, ctx)?;
    out.verify()?;
    if ctx.wants_dump(P::Out::NAME) && !ctx.dumps.iter().any(|(n, _)| n == P::Out::NAME) {
        ctx.dumps.push((P::Out::NAME.to_string(), out.pretty()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toy IR: a list of numbers whose "program" outputs its own contents.
    #[derive(Debug, PartialEq)]
    struct Nums(Vec<u64>);
    impl Ir for Nums {
        const NAME: &'static str = "nums";
        fn verify(&self) -> Result<()> {
            Ok(())
        }
        fn pretty(&self) -> String {
            format!("{:?}", self.0)
        }
        fn interpret(&self, _: &[u64], _: u64) -> Result<Observation> {
            Ok(self.0.clone())
        }
    }

    struct Double;
    impl Pass for Double {
        type In = Nums;
        type Out = Nums;
        fn name(&self) -> &'static str {
            "double"
        }
        fn run(&self, i: Nums, _: &mut Ctx) -> Result<Nums> {
            Ok(Nums(i.0.into_iter().map(|x| x * 2).collect()))
        }
    }

    #[test]
    fn passes_compose_and_dump() {
        let mut ctx = Ctx { emit_ir: vec!["nums".into()], ..Default::default() };
        let out = run_checked(&Double.then(Double), Nums(vec![1, 2]), &mut ctx).unwrap();
        assert_eq!(out, Nums(vec![4, 8]));
        assert_eq!(ctx.dumps, vec![("nums".to_string(), "[2, 4]".to_string())]);
    }
}
