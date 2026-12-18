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

//! Static checks after parsing: names are bound, nothing is defined twice,
//! constants are not rebound, `main` exists, built-ins get the right number of
//! arguments, and declarations are well formed.

use crate::ast::*;
use crate::diag::Diagnostic;
use crate::prim::{Prim, NIL, T};
use std::collections::HashMap;

pub fn check(p: &Program) -> Vec<Diagnostic> {
    let mut errs = Vec::new();
    let mut globals: HashMap<&str, &Ident> = HashMap::new();
    for d in &p.defs {
        constant(&d.name, &mut errs);
        if let Some(first) = globals.get(d.name.name.as_str()) {
            let (l, c) = p.file.line_col(first.span.start);
            errs.push(
                Diagnostic::new(d.name.span.clone(), format!("`{}` is defined twice", d.name.name))
                    .with_label("second definition")
                    .with_note(format!("first defined at line {l}, column {c}")),
            );
        } else {
            globals.insert(&d.name.name, &d.name);
        }
        for decl in &d.decls {
            if decl.name.name == "outputs" {
                let mut seen = Vec::new();
                for a in &decl.args {
                    match a {
                        Datum::Sym(s) if !seen.contains(&s) => seen.push(s),
                        Datum::Sym(s) => errs.push(
                            Diagnostic::new(decl.span.clone(), format!("output `{s}` is named twice")),
                        ),
                        other => errs.push(
                            Diagnostic::new(decl.span.clone(), format!("output names must be symbols, got {other}")),
                        ),
                    }
                }
            }
        }
    }
    if !globals.contains_key("main") {
        let end = p.file.text.len();
        errs.push(
            Diagnostic::new(end..end, "no `main` definition")
                .with_note("the program's result is the value of `main`, e.g. (defun main (x) (+ x 1))"),
        );
    }
    let mut cx = Checker { globals: &globals, scope: Vec::new(), errs: &mut errs };
    for d in &p.defs {
        cx.expr(&d.value);
    }
    errs
}

fn constant(x: &Ident, errs: &mut Vec<Diagnostic>) {
    if x.name == T || x.name == NIL {
        errs.push(
            Diagnostic::new(x.span.clone(), format!("`{}` is a constant and cannot be bound", x.name))
                .with_label("used as a name here"),
        );
    }
}

struct Checker<'a, 'e> {
    globals: &'a HashMap<&'a str, &'a Ident>,
    scope: Vec<&'a str>,
    errs: &'e mut Vec<Diagnostic>,
}

impl<'a> Checker<'a, '_> {
    fn is_local_or_global(&self, x: &str) -> bool {
        self.scope.contains(&x) || self.globals.contains_key(x)
    }

    fn binders(&mut self, names: impl Iterator<Item = &'a Ident>, what: &str) {
        let mut seen: Vec<&str> = Vec::new();
        for x in names {
            constant(x, self.errs);
            if seen.contains(&x.name.as_str()) {
                self.errs.push(
                    Diagnostic::new(x.span.clone(), format!("{what} `{}` appears twice", x.name))
                        .with_label("repeated here"),
                );
            }
            seen.push(&x.name);
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Int(_) | ExprKind::Quote(_) => {}
            ExprKind::Var(x) => {
                if !self.is_local_or_global(x) && Prim::from_name(x).is_none() && x != NIL && x != T {
                    self.errs.push(
                        Diagnostic::new(e.span.clone(), format!("unbound variable `{x}`"))
                            .with_label("not defined here"),
                    );
                }
            }
            ExprKind::Lambda(ps, body) => {
                self.binders(ps.names(), "parameter");
                let n = self.scope.len();
                self.scope.extend(ps.required.iter().map(|p| p.name.as_str()));
                // Defaults see the parameters before them.
                for (x, d) in &ps.optional {
                    if let Some(d) = d {
                        self.expr(d);
                    }
                    self.scope.push(&x.name);
                }
                self.scope.extend(ps.rest.iter().map(|p| p.name.as_str()));
                self.expr(body);
                self.scope.truncate(n);
            }
            ExprKind::Let(bs, body) => {
                self.binders(bs.iter().map(|(x, _)| x), "binding");
                for (_, v) in bs {
                    self.expr(v);
                }
                let n = self.scope.len();
                self.scope.extend(bs.iter().map(|(x, _)| x.name.as_str()));
                self.expr(body);
                self.scope.truncate(n);
            }
            ExprKind::If(c, t, f) => {
                for x in [c, t, f] {
                    self.expr(x);
                }
            }
            ExprKind::Or(es) | ExprKind::Progn(es) => {
                for x in es {
                    self.expr(x);
                }
            }
            ExprKind::App(f, args) => {
                if let ExprKind::Var(x) = &f.kind {
                    if !self.is_local_or_global(x) {
                        if let Some(Err(m)) = Prim::from_name(x).map(|p| p.check_arity(args.len())) {
                            self.errs.push(Diagnostic::new(e.span.clone(), m).with_label("in this call"));
                        }
                    }
                }
                self.expr(f);
                for a in args {
                    self.expr(a);
                }
            }
        }
    }
}
