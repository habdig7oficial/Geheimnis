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

//! Abstract syntax tree produced by the grammar (`grammar.lalrpop`), and the
//! helpers the grammar uses to rewrite derived forms into core forms.

use crate::diag::Diagnostic;
use std::fmt::{self, Write};
use std::rc::Rc;

/// Byte range in the source file.
pub type Span = std::ops::Range<usize>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// Core forms. Everything else (let*, cond, when, unless, and) is rewritten
/// into these by the grammar.
#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    /// A variable, function name, or the constants `t` / `nil`.
    Var(String),
    Quote(Datum),
    Lambda(LambdaList, Box<Expr>),
    /// Parallel `let`: every binding is evaluated in the enclosing scope.
    Let(Vec<(Ident, Expr)>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `(or ...)`: the first non-nil value (kept as a node so arguments are
    /// evaluated once).
    Or(Vec<Expr>),
    /// `(progn ...)`: evaluate in order, value of the last (nil if empty).
    Progn(Vec<Expr>),
    App(Box<Expr>, Vec<Expr>),
}

/// Parameters: `(a b &optional (c 0) d &rest more)`.
#[derive(Debug, Clone, Default)]
pub struct LambdaList {
    pub required: Vec<Ident>,
    /// Optional parameters with their default values (`nil` when absent).
    pub optional: Vec<(Ident, Option<Expr>)>,
    /// Receives the remaining arguments as a list.
    pub rest: Option<Ident>,
}

impl LambdaList {
    /// Every parameter name, in order.
    pub fn names(&self) -> impl Iterator<Item = &Ident> {
        self.required.iter().chain(self.optional.iter().map(|(x, _)| x)).chain(self.rest.iter())
    }

    /// Does `n` arguments fit? The error text says what was expected.
    pub fn check_count(&self, n: usize) -> Result<(), String> {
        let (lo, hi) = (self.required.len(), self.required.len() + self.optional.len());
        if n >= lo && (self.rest.is_some() || n <= hi) {
            return Ok(());
        }
        let want = if self.rest.is_some() {
            format!("at least {lo}")
        } else if hi > lo {
            format!("{lo} to {hi}")
        } else {
            format!("{lo}")
        };
        Err(format!("function takes {want} argument(s), got {n}"))
    }
}

/// One element of a parameter list as written.
pub enum Param {
    Name(Ident),
    /// `(name default)`
    Default(Ident, Expr, Span),
}

/// Sort a parameter list into required, `&optional` and `&rest` parts.
pub fn lambda_list(ps: Vec<Param>, span: Span) -> Result<LambdaList, Diagnostic> {
    #[derive(PartialEq)]
    enum Mode {
        Required,
        Optional,
        Rest,
        Done,
    }
    let mut ll = LambdaList::default();
    let mut mode = Mode::Required;
    for p in ps {
        match p {
            Param::Name(x) if x.name == "&optional" => {
                if mode != Mode::Required {
                    return Err(Diagnostic::new(x.span, "`&optional` must come once, before `&rest`"));
                }
                mode = Mode::Optional;
            }
            Param::Name(x) if x.name == "&rest" || x.name == "&body" => {
                if mode == Mode::Rest || mode == Mode::Done {
                    return Err(Diagnostic::new(x.span, format!("`{}` may only appear once", x.name)));
                }
                mode = Mode::Rest;
            }
            Param::Name(x) if x.name.starts_with('&') => {
                return Err(Diagnostic::new(x.span.clone(), format!("`{}` is not supported", x.name))
                    .with_label("lambda-list keyword")
                    .with_note("supported: &optional and &rest"));
            }
            Param::Name(x) => match mode {
                Mode::Required => ll.required.push(x),
                Mode::Optional => ll.optional.push((x, None)),
                Mode::Rest => {
                    ll.rest = Some(x);
                    mode = Mode::Done;
                }
                Mode::Done => {
                    return Err(Diagnostic::new(x.span, "only one name may follow `&rest`"));
                }
            },
            Param::Default(x, e, s) => match mode {
                Mode::Optional => ll.optional.push((x, Some(e))),
                _ => return Err(Diagnostic::new(s, "a default value is only allowed after `&optional`")),
            },
        }
    }
    if mode == Mode::Rest {
        return Err(Diagnostic::new(span, "`&rest` needs a name after it"));
    }
    Ok(ll)
}

impl fmt::Display for LambdaList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = self.required.iter().map(|x| x.name.clone()).collect();
        if !self.optional.is_empty() {
            parts.push("&optional".into());
            for (x, d) in &self.optional {
                parts.push(match d {
                    Some(d) => format!("({} {d})", x.name),
                    None => x.name.clone(),
                });
            }
        }
        if let Some(r) = &self.rest {
            parts.push(format!("&rest {}", r.name));
        }
        write!(f, "({})", parts.join(" "))
    }
}

/// Quoted data: `'(1 2 a)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Datum {
    Int(i64),
    Sym(String),
    List(Vec<Datum>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    Defun,
    Defparameter,
    Defvar,
}

/// A declaration such as `(outputs sum carry)` inside `(declare ...)`.
#[derive(Debug, Clone)]
pub struct Decl {
    pub name: Ident,
    pub args: Vec<Datum>,
    pub span: Span,
}

/// A top-level definition. Top-level names are mutually recursive.
#[derive(Debug, Clone)]
pub struct Define {
    pub kind: DefKind,
    pub name: Ident,
    pub doc: Option<String>,
    pub decls: Vec<Decl>,
    /// For `defun`, a `Lambda`.
    pub value: Expr,
}

impl Define {
    pub fn decl(&self, name: &str) -> Option<&Decl> {
        self.decls.iter().find(|d| d.name.name == name)
    }
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
}

impl SourceFile {
    /// 1-based line and column of a byte offset.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let before = &self.text[..offset.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        (line, col)
    }
}

/// A parsed program: a list of definitions, one of which is `main`.
#[derive(Debug, Clone)]
pub struct Program {
    pub defs: Vec<Define>,
    pub file: Rc<SourceFile>,
}

// ---- Helpers used by the grammar ----------------------------------------------

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Expr {
        Expr { kind, span }
    }
}

pub fn nil(span: Span) -> Expr {
    Expr::new(ExprKind::Var("nil".into()), span)
}

fn t(span: Span) -> Expr {
    Expr::new(ExprKind::Var("t".into()), span)
}

/// A body of one or more forms.
pub fn progn(mut es: Vec<Expr>, span: Span) -> Expr {
    if es.len() == 1 { es.pop().unwrap() } else { Expr::new(ExprKind::Progn(es), span) }
}

/// `(let* ((a 1) (b a)) body)` = `(let ((a 1)) (let ((b a)) body))`.
pub fn let_star(bs: Vec<(Ident, Expr)>, body: Expr, span: Span) -> Expr {
    if bs.is_empty() {
        return Expr::new(ExprKind::Let(vec![], Box::new(body)), span);
    }
    bs.into_iter().rev().fold(body, |acc, b| Expr::new(ExprKind::Let(vec![b], Box::new(acc)), span.clone()))
}

/// `(cond (test body...) ...)` = nested `if`s; a clause without a body yields its test.
pub fn cond(clauses: Vec<(Expr, Vec<Expr>)>, span: Span) -> Expr {
    clauses.into_iter().rev().fold(nil(span.clone()), |rest, (test, body)| {
        if body.is_empty() {
            Expr::new(ExprKind::Or(vec![test, rest]), span.clone())
        } else {
            let s = body[0].span.start..body.last().unwrap().span.end;
            Expr::new(ExprKind::If(Box::new(test), Box::new(progn(body, s)), Box::new(rest)), span.clone())
        }
    })
}

pub fn when(c: Expr, body: Expr, span: Span) -> Expr {
    let end = span.end;
    Expr::new(ExprKind::If(Box::new(c), Box::new(body), Box::new(nil(end..end))), span)
}

pub fn unless(c: Expr, body: Expr, span: Span) -> Expr {
    let end = span.end;
    Expr::new(ExprKind::If(Box::new(c), Box::new(nil(end..end)), Box::new(body)), span)
}

/// `(and a b c)` = `(if a (if b c nil) nil)`; `(and)` = `t`.
pub fn and(mut es: Vec<Expr>, span: Span) -> Expr {
    match es.len() {
        0 => t(span),
        1 => es.pop().unwrap(),
        _ => {
            let first = es.remove(0);
            let rest = and(es, span.clone());
            let end = span.end;
            Expr::new(ExprKind::If(Box::new(first), Box::new(rest), Box::new(nil(end..end))), span)
        }
    }
}

/// Common Lisp reads symbols case-insensitively: lower-case the source outside
/// strings and comments. ASCII only, so byte offsets are unchanged.
pub fn fold_case(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            // string: copy through the closing quote
            out.push(c);
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' && i + 1 < b.len() {
                    out.push(b[i]);
                    i += 1;
                }
                out.push(b[i]);
                i += 1;
            }
            if i < b.len() {
                out.push(b[i]);
                i += 1;
            }
        } else if c == b';' {
            while i < b.len() && b[i] != b'\n' {
                out.push(b[i]);
                i += 1;
            }
        } else if c == b'#' && b.get(i + 1) == Some(&b'|') {
            let end = text[i + 2..].find("|#").map_or(b.len(), |e| i + 2 + e + 2);
            out.extend_from_slice(&b[i..end]);
            i = end;
        } else {
            out.push(c.to_ascii_lowercase());
            i += 1;
        }
    }
    String::from_utf8(out).expect("ASCII case folding keeps UTF-8 valid")
}

// ---- Printing -----------------------------------------------------------------

impl Program {
    pub fn get(&self, name: &str) -> Option<&Define> {
        self.defs.iter().find(|d| d.name.name == name)
    }

    /// Indented tree showing exactly how the program was parsed (`--emit-ir=ast`),
    /// after derived forms were rewritten.
    pub fn tree(&self) -> String {
        let mut out = String::new();
        for d in &self.defs {
            let kind = match d.kind {
                DefKind::Defun => "defun",
                DefKind::Defparameter => "defparameter",
                DefKind::Defvar => "defvar",
            };
            let _ = writeln!(out, "{kind} {}", d.name.name);
            for decl in &d.decls {
                let args: Vec<String> = decl.args.iter().map(|a| a.to_string()).collect();
                let _ = writeln!(out, "  declare {} {}", decl.name.name, args.join(" "));
            }
            tree(&d.value, 1, &mut out);
        }
        out
    }
}

fn tree(e: &Expr, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    let node = |label: &str, kids: &[&Expr], out: &mut String| {
        let _ = writeln!(out, "{pad}{label}");
        for k in kids {
            tree(k, depth + 1, out);
        }
    };
    match &e.kind {
        ExprKind::Int(n) => node(&format!("int {n}"), &[], out),
        ExprKind::Var(x) => node(&format!("var {x}"), &[], out),
        ExprKind::Quote(d) => node(&format!("quote {d}"), &[], out),
        ExprKind::Lambda(ps, body) => node(&format!("lambda {ps}"), &[body], out),
        ExprKind::Let(bs, body) => {
            let _ = writeln!(out, "{pad}let");
            for (x, v) in bs {
                let _ = writeln!(out, "{pad}  {} =", x.name);
                tree(v, depth + 2, out);
            }
            let _ = writeln!(out, "{pad}  in");
            tree(body, depth + 2, out);
        }
        ExprKind::If(c, t, f) => node("if", &[c, t, f], out),
        ExprKind::Or(es) => node("or", &es.iter().collect::<Vec<_>>(), out),
        ExprKind::Progn(es) => node("progn", &es.iter().collect::<Vec<_>>(), out),
        ExprKind::App(f, args) => {
            let mut kids = vec![&**f];
            kids.extend(args.iter());
            node("app", &kids, out)
        }
    }
}

impl fmt::Display for Datum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Datum::Int(n) => write!(f, "{n}"),
            Datum::Sym(s) => f.write_str(s),
            Datum::List(xs) => {
                let parts: Vec<String> = xs.iter().map(|x| x.to_string()).collect();
                write!(f, "({})", parts.join(" "))
            }
        }
    }
}

/// Prints expressions back as source text (re-parses to the same tree).
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, head: &str, es: &[Expr]| {
            f.write_str("(")?;
            f.write_str(head)?;
            for e in es {
                write!(f, " {e}")?;
            }
            f.write_str(")")
        };
        match &self.kind {
            ExprKind::Int(n) => write!(f, "{n}"),
            ExprKind::Var(x) => f.write_str(x),
            ExprKind::Quote(d) => write!(f, "'{d}"),
            ExprKind::Lambda(ps, body) => write!(f, "(lambda {ps} {body})"),
            ExprKind::Let(bs, body) => {
                f.write_str("(let (")?;
                for (i, (x, v)) in bs.iter().enumerate() {
                    write!(f, "{}({} {v})", if i > 0 { " " } else { "" }, x.name)?;
                }
                write!(f, ") {body})")
            }
            ExprKind::If(c, t, e) => write!(f, "(if {c} {t} {e})"),
            ExprKind::Or(es) => list(f, "or", es),
            ExprKind::Progn(es) => list(f, "progn", es),
            ExprKind::App(func, args) => list(f, &func.to_string(), args),
        }
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in &self.defs {
            let doc = d.doc.as_ref().map(|s| format!(" \"{s}\"")).unwrap_or_default();
            match (&d.kind, &d.value.kind) {
                (DefKind::Defun, ExprKind::Lambda(ps, body)) => {
                    write!(f, "(defun {} {ps}{doc}", d.name.name)?;
                    if !d.decls.is_empty() {
                        f.write_str(" (declare")?;
                        for decl in &d.decls {
                            let args: Vec<String> = decl.args.iter().map(|a| a.to_string()).collect();
                            write!(f, " ({} {})", decl.name.name, args.join(" "))?;
                        }
                        f.write_str(")")?;
                    }
                    writeln!(f, " {body})")?;
                }
                (kind, _) => {
                    let kw = if *kind == DefKind::Defvar { "defvar" } else { "defparameter" };
                    writeln!(f, "({kw} {} {}{doc})", d.name.name, d.value)?;
                }
            }
        }
        Ok(())
    }
}
