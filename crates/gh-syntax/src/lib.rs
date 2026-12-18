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

//! Front end of the source language: a Common Lisp subset.
//!
//! The syntax is defined entirely in `grammar.lalrpop`; the parser is
//! generated from it at build time. Extending the language means adding a rule
//! there (plus, for a new core form, its AST variant in [`ast`]); conflicts
//! are reported by `cargo build`.
//!
//! ```lisp
//! ;; a full adder: runs as ordinary Lisp, or compiles to a circuit
//! (defun main (a b cin)
//!   (declare (outputs sum cout))
//!   (list (xor a b cin)
//!         (or (and a b) (and cin (xor a b)))))
//! ```
//!
//! Forms: `defun`, `defparameter`, `defvar`, `lambda`, `let`, `let*`, `if`,
//! `cond`, `when`, `unless`, `and`, `or`, `progn`, `quote`/`'`, `function`/`#'`.
//! Built-ins are listed in [`prim`]. Functions and variables share one
//! namespace, so `(f x)` works for a function-valued variable too
//! (`funcall` is also available).
//!
//! [`Program::to_netlist`] compiles a program to a logic circuit (see
//! [`circuit`]), which the Game of Life backend turns into a pattern.

pub mod ast;
pub mod check;
pub mod circuit;
pub mod diag;
pub mod eval;
pub mod gates;
pub mod prim;

lalrpop_util::lalrpop_mod!(
    #[allow(clippy::all, unused)]
    grammar
);

pub use ast::{Datum, DefKind, Define, Expr, ExprKind, Ident, Program, SourceFile, Span};
pub use circuit::{Elaborated, LispToNetlist};
pub use diag::{Diagnostic, Diagnostics};
pub use eval::{run_main, Arg, Value};

use lalrpop_util::ParseError;
use std::rc::Rc;

/// Parse only (no scope checks).
pub fn parse(name: &str, text: &str) -> Result<Program, Diagnostics> {
    let file = Rc::new(SourceFile { name: name.to_string(), text: text.to_string() });
    let folded = ast::fold_case(text);
    match grammar::ProgramParser::new().parse(&folded) {
        Ok(defs) => Ok(Program { defs, file }),
        Err(e) => Err(Diagnostics { list: vec![parse_error(e, &folded)], file }),
    }
}

/// Parse and check: the usual entry point.
pub fn load(name: &str, text: &str) -> Result<Program, Diagnostics> {
    let p = parse(name, text)?;
    p.check()?;
    Ok(p)
}

/// Does this text look like Lisp (first non-comment character is `(`)?
pub fn looks_like_lisp(text: &str) -> bool {
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix(';') {
            rest = r.split_once('\n').map_or("", |x| x.1);
        } else if let Some(r) = rest.strip_prefix("#|") {
            rest = r.split_once("|#").map_or("", |x| x.1);
        } else {
            return rest.starts_with('(');
        }
    }
}

impl Program {
    pub fn check(&self) -> Result<(), Diagnostics> {
        let list = check::check(self);
        if list.is_empty() { Ok(()) } else { Err(Diagnostics { file: self.file.clone(), list }) }
    }

    /// Run `main` on inputs, rendering errors against the source.
    pub fn run(&self, inputs: &[Arg], fuel: u64) -> Result<Value<'_>, Diagnostics> {
        run_main(self, inputs, fuel).map_err(|d| Diagnostics { file: self.file.clone(), list: vec![d] })
    }
}

impl gh_pass::Ir for Program {
    const NAME: &'static str = "ast";

    fn verify(&self) -> gh_pass::Result<()> {
        Ok(self.check()?)
    }

    fn pretty(&self) -> String {
        self.tree()
    }

    fn interpret(&self, input: &[u64], fuel: u64) -> gh_pass::Result<gh_pass::Observation> {
        let inputs: Vec<Arg> = input.iter().map(|&x| Arg::Int(x as i64)).collect();
        let v = self.run(&inputs, fuel)?;
        v.observe().map_err(|m| gh_pass::Error::new("ast", m))
    }
}

/// Turn the generator's token names into words a user understands.
fn describe(token: &str) -> String {
    if token.starts_with("r#\"[+-]?[0-9]") {
        "an integer".into()
    } else if token.starts_with("r#\"[a-z0-9_") {
        "a name".into()
    } else if token.starts_with("r#") {
        "a string".into()
    } else {
        token.replace('"', "`")
    }
}

fn expected(list: &[String]) -> String {
    let mut words: Vec<String> = list.iter().map(|t| describe(t)).collect();
    words.sort();
    words.dedup();
    if words.len() > 6 {
        return "expected an expression".into();
    }
    match words.len() {
        0 => String::new(),
        1 => format!("expected {}", words[0]),
        n => format!("expected one of {} or {}", words[..n - 1].join(", "), words[n - 1]),
    }
}

fn parse_error(e: ParseError<usize, grammar::Token<'_>, Diagnostic>, text: &str) -> Diagnostic {
    match e {
        ParseError::InvalidToken { location } => {
            let ch = text[location..].chars().next().unwrap_or(' ');
            Diagnostic::new(location..location + ch.len_utf8(), format!("unexpected character `{ch}`"))
                .with_label("not part of the language")
        }
        ParseError::UnrecognizedEof { location, expected: exp } => {
            let mut d = Diagnostic::new(location..location, "unexpected end of file").with_label(expected(&exp));
            if exp.iter().any(|t| t == "\")\"") {
                d = d.with_note("a `(` is missing its `)`");
            }
            d
        }
        ParseError::UnrecognizedToken { token: (l, tok, r), expected: exp } => {
            Diagnostic::new(l..r, format!("unexpected `{}`", tok.1)).with_label(expected(&exp))
        }
        ParseError::ExtraToken { token: (l, tok, r) } => {
            Diagnostic::new(l..r, format!("unexpected `{}`", tok.1)).with_label("extra token")
        }
        ParseError::User { error } => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<Arg> {
        s.split_whitespace().map(|a| a.parse().unwrap()).collect()
    }

    fn eval(src: &str, inputs: &str) -> String {
        let p = load("test.lisp", src).unwrap_or_else(|d| panic!("{}", d.render(false)));
        let v = p.run(&args(inputs), 100_000_000).unwrap_or_else(|d| panic!("{}", d.render(false)));
        v.to_string()
    }

    fn errors(src: &str) -> String {
        match load("test.lisp", src) {
            Ok(_) => panic!("expected an error"),
            Err(d) => d.to_string(),
        }
    }

    #[test]
    fn common_lisp_forms() {
        assert_eq!(eval("(defparameter main (+ 1 2 3))", ""), "6");
        assert_eq!(eval("(defun main (x y) (if (< x y) y x))", "3 9"), "9");
        assert_eq!(eval("(defun main () (let* ((x 2) (y (* x 3))) (- y)))", ""), "-6");
        assert_eq!(eval("(defun main () (funcall #'(lambda (x) (1+ x)) 5))", ""), "6");
        assert_eq!(eval("(defun main () (list 1 t nil '(a b) (cons 2 nil)))", ""), "(1 T NIL (A B) (2))");
        assert_eq!(eval("(defun main () (cons 1 2))", ""), "(1 . 2)");
        assert_eq!(eval("(defun main (x) (cond ((< x 0) 'neg) ((= x 0) 'zero) (t 'pos)))", "-4"), "NEG");
        assert_eq!(eval("(defun main (x) (cond ((< x 0) 'neg) ((= x 0) 'zero) (t 'pos)))", "0"), "ZERO");
        assert_eq!(eval("(defun main (x) (when (> x 1) 'big))", "0"), "NIL");
        assert_eq!(eval("(defun main (x) (unless (> x 1) 'small))", "0"), "SMALL");
        assert_eq!(eval("(defun main () (and 1 2 3))", ""), "3");
        assert_eq!(eval("(defun main () (or nil 4 5))", ""), "4");
        assert_eq!(eval("(defun main () (progn 1 2 3))", ""), "3");
        assert_eq!(eval("(defun main () (mapcar #'1+ '(1 2 3)))", ""), "(2 3 4)");
        assert_eq!(eval("(defun main () (reduce #'+ '(1 2 3 4)))", ""), "10");
        assert_eq!(eval("(defun main () (apply #'max '(3 9 2)))", ""), "9");
        assert_eq!(eval("(defun main () (list (car nil) (nth 1 '(a b c)) (length '(1 2)) (reverse '(1 2 3))))", ""), "(NIL B 2 (3 2 1))");
        assert_eq!(eval("(defun main () (append '(1) '(2 3) '(4)))", ""), "(1 2 3 4)");
        assert_eq!(eval("(defun main () (list (floor -7 2) (truncate -7 2) (mod -7 2) (rem -7 2)))", ""), "(-4 -3 1 -1)");
    }

    #[test]
    fn empty_bodies_return_nil() {
        let src = "(defun f ()) (defun h (x) (declare (ignore x)))
                   (defun main () (let ((a 1))) (let* ((b 2))) (when t)
                     (list (f) (h 1) ((lambda ())) (let ((a 1)))))";
        assert_eq!(eval(src, ""), "(NIL NIL NIL NIL)");
        assert_eq!(eval("(defun main ()\n  (let ((a 1)))\n  nil)", ""), "NIL");
    }

    #[test]
    fn symbols_are_case_insensitive_and_docstrings_are_kept() {
        assert_eq!(eval("(DEFUN Main (X) \"Doc String\" (* x X))", "4"), "16");
        let p = load("t", "(defun main () \"Keep Me\" 1)").unwrap();
        assert_eq!(p.defs[0].doc.as_deref(), Some("Keep Me"));
    }

    #[test]
    fn let_is_parallel_and_lexical() {
        assert_eq!(eval("(defun main () (let ((x 1)) (let ((x 2) (y x)) y)))", ""), "1");
        assert_eq!(eval("(defun k (x) (lambda (y) x)) (defun main () (funcall (k 7) 0))", ""), "7");
        assert_eq!(eval("(defun main () (let (a (b) (c 3)) (list a b c)))", ""), "(NIL NIL 3)");
    }

    #[test]
    fn tail_calls_do_not_grow_the_stack() {
        let src = "(defun lp (n acc) (if (zerop n) acc (lp (1- n) (1+ acc)))) (defun main (n) (lp n 0))";
        assert_eq!(eval(src, "100000"), "100000");
    }

    #[test]
    fn deep_recursion_is_an_error_not_a_crash() {
        let src = "(defun down (n) (if (zerop n) 0 (+ 1 (down (- n 1))))) (defun main (n) (down n))";
        assert_eq!(eval(src, "200000"), "200000");
        let p = load("t", src).unwrap();
        assert!(p.run(&args("2000000"), u64::MAX).unwrap_err().to_string().contains("too deep"));
    }

    #[test]
    fn builtins_can_be_shadowed() {
        assert_eq!(eval("(defun + (a b) (* a b)) (defun main () (+ 3 4))", ""), "12");
    }

    #[test]
    fn syntax_errors_point_at_the_problem() {
        assert_eq!(errors("(defun main () (+ 1 2)"), "test.lisp:1:23: unexpected end of file");
        assert_eq!(errors("(defun main x x)"), "test.lisp:1:13: unexpected `x`");
        assert_eq!(errors("(defun main () [1])"), "test.lisp:1:16: unexpected character `[`");
        assert!(errors("(defun main () 99999999999999999999)").contains("does not fit"));
    }

    #[test]
    fn scope_errors_are_all_reported() {
        let e = errors("(defun f (x x) y) (defparameter f 1) (defun main () (cons 1)) (defun g (t) t)");
        assert!(e.contains("parameter `x` appears twice"), "{e}");
        assert!(e.contains("unbound variable `y`"), "{e}");
        assert!(e.contains("`f` is defined twice"), "{e}");
        assert!(e.contains("`cons` takes 2 arguments, got 1"), "{e}");
        assert!(e.contains("`t` is a constant"), "{e}");
        assert!(errors("(defun f () 1)").contains("no `main`"));
    }

    #[test]
    fn runtime_errors_have_spans() {
        let p = load("t.lisp", "(defun main () (+ 1 'a))").unwrap();
        assert_eq!(p.run(&[], 100).unwrap_err().to_string(), "t.lisp:1:16: `+` needs integers, got A");
        let p = load("t.lisp", "(defun f () (f))\n(defun main () (f))").unwrap();
        assert!(p.run(&[], 1000).unwrap_err().to_string().contains("out of fuel"));
    }

    #[test]
    fn rendered_errors_show_the_source() {
        let d = load("t.lisp", "(defun main ()\n  (foo 1))").unwrap_err();
        let r = d.render(false);
        assert!(r.contains("unbound variable `foo`") && r.contains("(foo 1)"), "{r}");
    }

    #[test]
    fn keywords_inside_quoted_data_are_symbols() {
        assert_eq!(eval("(defun main () '(if (lambda) let*))", ""), "(IF (LAMBDA) LET*)");
        assert_eq!(eval("(defun lambda2 (x) x) (defun main () (lambda2 4))", ""), "4");
        assert_eq!(eval("(defun main () (- 5 -3))", ""), "8");
    }

    #[test]
    fn gates_on_known_values() {
        assert_eq!(eval("(defun main () (list (xor t nil) (nand t t) (nor nil nil) (xnor t nil) (not 3)))", ""), "(T NIL T NIL NIL)");
    }

    #[test]
    fn recognises_lisp_source() {
        assert!(looks_like_lisp("; hi\n#| block |#\n (defun main () 1)"));
        assert!(!looks_like_lisp("# netlist\ninput a\n"));
    }

    // ---- circuits -------------------------------------------------------------

    /// Compiles `src` to a netlist and checks it against the interpreter on every input.
    fn circuit(src: &str) -> gh_netlist::Netlist {
        let p = load("c.lisp", src).unwrap_or_else(|d| panic!("{}", d.render(false)));
        let n = p.to_netlist(circuit::FUEL).unwrap_or_else(|d| panic!("{}", d.render(false)));
        let k = n.inputs.len();
        for v in 0..1u32 << k {
            let bits: Vec<bool> = (0..k).map(|i| v >> (k - 1 - i) & 1 == 1).collect();
            let want = p.run(&bits.iter().map(|&b| Arg::Bool(b)).collect::<Vec<_>>(), 10_000_000).unwrap();
            let want: Vec<bool> = want.observe().unwrap().iter().map(|&x| x == 1).collect();
            assert_eq!(n.eval(&bits).unwrap(), want, "inputs {bits:?}\n{n}");
        }
        n
    }

    #[test]
    fn full_adder_circuit() {
        let n = circuit(
            "(defun main (a b cin) (declare (outputs sum cout))
               (list (xor a b cin) (or (and a b) (and cin (xor a b)))))",
        );
        assert_eq!(n.inputs, ["a", "b", "cin"]);
        assert_eq!(n.outputs, ["sum", "cout"]);
    }

    #[test]
    fn if_and_cond_on_inputs_become_multiplexers() {
        circuit("(defun main (s a b) (if s a b))");
        circuit("(defun main (a b c) (cond ((and a b) c) (a (not c)) (t (xor b c))))");
        circuit("(defun main (a b) (if a (list b t) (list nil b)))");
        circuit("(defun main (a b) (eq a b))");
        circuit("(defun main (a b) (when a (not b)))");
        circuit("(defun main (a b c) (or a (and b c)))");
    }

    #[test]
    fn compile_time_code_generates_hardware() {
        // A ripple-carry adder built by recursion over lists of input wires.
        let n = circuit(
            "(defun full-adder (a b c) (list (xor a b c) (or (and a b) (and c (xor a b)))))
             (defun ripple (as bs c)
               (if (null as) (list c)
                   (let ((r (full-adder (car as) (car bs) c)))
                     (cons (first r) (ripple (cdr as) (cdr bs) (second r))))))
             (defun main (a0 a1 a2 b0 b1 b2) (ripple (list a0 a1 a2) (list b0 b1 b2) nil))",
        );
        assert_eq!(n.outputs, ["out0", "out1", "out2", "out3"]);
        // Parity of 5 inputs with reduce + mapcar.
        circuit("(defun main (a b c d e) (reduce #'xor (mapcar #'not (list a b c d e))))");
    }

    #[test]
    fn constant_and_passthrough_outputs() {
        let n = circuit("(defun main (a) (list a t nil (not (not a))))");
        assert_eq!(n.outputs.len(), 4);
    }

    #[test]
    fn circuit_errors_are_explained() {
        let p = load("c.lisp", "(defun main (a) (+ a 1))").unwrap();
        assert!(p.to_netlist(1000).unwrap_err().to_string().contains("circuit values are bits"));
        let p = load("c.lisp", "(defun main (a) (if a 1 2))").unwrap();
        assert!(p.to_netlist(1000).unwrap_err().to_string().contains("cannot be combined"));
        let p = load("c.lisp", "(defun f (a) (if a t (f a))) (defun main (a) (f a))").unwrap();
        let e = p.to_netlist(10_000).unwrap_err().render(false);
        assert!(e.contains("out of fuel") && e.contains("never ends"), "{e}");
        let p = load("c.lisp", "(defun main (a) (declare (outputs x y)) a)").unwrap();
        assert!(p.to_netlist(1000).unwrap_err().to_string().contains("2 output name(s) declared"));
        let p = load("c.lisp", "(defun main (a) 5)").unwrap();
        assert!(p.to_netlist(1000).unwrap_err().to_string().contains("must return a bit"));
    }

    // ---- &optional / &rest and slices ------------------------------------------

    #[test]
    fn optional_and_rest_parameters() {
        let src = "(defun f (a &optional (b (* a 10)) c &rest more) (list a b c more))
                   (defun main () (list (f 1) (f 1 2) (f 1 2 3) (f 1 2 3 4 5)))";
        assert_eq!(eval(src, ""), "((1 10 NIL NIL) (1 2 NIL NIL) (1 2 3 NIL) (1 2 3 (4 5)))");
        assert_eq!(eval("(defun sum (&rest xs) (reduce #'+ xs)) (defun main () (sum 1 2 3))", ""), "6");
        assert_eq!(eval("(defun main () (funcall (lambda (&rest xs) (length xs)) 1 2 3))", ""), "3");
        let p = load("t", "(defun f (a &optional b) a) (defun main () (f 1 2 3))").unwrap();
        assert!(p.run(&[], 1000).unwrap_err().to_string().contains("1 to 2 argument(s), got 3"));
        assert!(errors("(defun f (a &rest) a) (defun main () 1)").contains("`&rest` needs a name"));
        assert!(errors("(defun f (&key a) a) (defun main () 1)").contains("`&key` is not supported"));
        assert!(errors("(defun f ((a 1)) a) (defun main () 1)").contains("only allowed after `&optional`"));
        assert!(errors("(defun f (&optional (a b)) a) (defun main () 1)").contains("unbound variable `b`"));
    }

    #[test]
    fn list_slices() {
        let l = "'(a b c d e)";
        assert_eq!(eval(&format!("(defun main () (subseq {l} 1 3))"), ""), "(B C)");
        assert_eq!(eval(&format!("(defun main () (subseq {l} 3))"), ""), "(D E)");
        assert_eq!(eval(&format!("(defun main () (nthcdr 2 {l}))"), ""), "(C D E)");
        assert_eq!(eval(&format!("(defun main () (list (last {l}) (butlast {l}) (butlast {l} 3)))"), ""), "((E) (A B C D) (A B))");
        let p = load("t", "(defun main () (subseq '(1 2) 1 5))").unwrap();
        assert!(p.run(&[], 1000).unwrap_err().to_string().contains("outside a list of length 2"));
    }

    #[test]
    fn rest_in_a_circuit_function() {
        // &rest works inside the circuit, and an entry's &rest list gets two inputs.
        circuit("(defun all (&rest bits) (reduce (lambda (a b) (and a b)) bits)) (defun main (a b c) (all a b c))");
        let p = load("c", "(defun main (&rest bits) (car bits))").unwrap();
        assert_eq!(p.to_netlist(1000).unwrap().inputs, ["bits0", "bits1"]);
    }

    // ---- which function built which gate ------------------------------------

    #[test]
    fn gates_are_attributed_to_their_function() {
        let p = load("c", "(defun f (a b) (and a b)) (defun main (a b c) (or (f a b) c))").unwrap();
        let e = p.to_circuit("main", circuit::FUEL).unwrap();
        let (n, labels) = (&e.netlist, &e.owner);
        let label_of = |op: gh_netlist::Op| {
            let (name, _) = n.defs.iter().find(|(_, e)| matches!(e, gh_netlist::Operand::Expr(o, _) if *o == op)).unwrap();
            labels[name].clone()
        };
        assert_eq!(label_of(gh_netlist::Op::And), "f");
        assert_eq!(label_of(gh_netlist::Op::Or), "main");
        assert_eq!(labels["a"], circuit::INPUTS);
    }

    #[test]
    fn inclusive_regions_follow_the_call_chain() {
        // main -> outer -> (non-tail) inner: inner's gate is within all three.
        let p = load(
            "c",
            "(defun inner (a b) (xor a b))
             (defun outer (a b c) (and (inner a b) c))
             (defun unused (a) (not a))
             (defun main (a b c) (outer a b c))",
        )
        .unwrap();
        let e = p.to_circuit("main", circuit::FUEL).unwrap();
        let xor = e.netlist.defs.iter().find(|(_, o)| matches!(o, gh_netlist::Operand::Expr(gh_netlist::Op::Xor, _))).unwrap();
        let mut w = e.within[&xor.0].clone();
        w.sort();
        assert_eq!(w, ["inner", "main", "outer"]);
        assert_eq!(e.owner[&xor.0], "inner");
        assert!(e.within.values().all(|fs| fs.iter().any(|f| f == "main") && !fs.iter().any(|f| f == "unused")));
    }

    #[test]
    fn tail_callers_contain_their_callees() {
        // `wrap` tail-calls `inner` (directly and through apply): its region has inner's gate.
        for call in ["(inner a b)", "(apply #'inner (list a b))", "(funcall #'inner a b)"] {
            let src = format!(
                "(defun inner (a b) (xor a b)) (defun wrap (a b) {call}) (defun main (a b c) (and (wrap a b) c))"
            );
            let e = load("c", &src).unwrap().to_circuit("main", circuit::FUEL).unwrap();
            let (name, _) = e.netlist.defs.iter().find(|(_, o)| matches!(o, gh_netlist::Operand::Expr(gh_netlist::Op::Xor, _))).unwrap();
            assert!(e.within[name].iter().any(|f| f == "wrap"), "{call}: {:?}", e.within[name]);
            assert_eq!(e.owner[name], "inner");
        }
        // A long tail-recursive loop still runs in constant space.
        let src = "(defun lp (n acc) (if (zerop n) acc (lp (1- n) (xor acc t)))) (defun main (a) (and a (lp 100001 nil)))";
        circuit(src);
    }

    #[test]
    fn rest_entries_get_two_inputs() {
        let p = load(
            "c",
            "(defun any-of (&rest bits) (reduce (lambda (a b) (or a b)) bits))
             (defun pick (s &rest xs) (if s (first xs) (second xs)))
             (defun main (a b) (any-of a b))",
        )
        .unwrap();
        let n = p.to_circuit("any-of", circuit::FUEL).unwrap().netlist;
        assert_eq!(n.inputs, ["bits0", "bits1"]);
        for (i, want) in [(0b00, false), (0b01, true), (0b10, true), (0b11, true)] {
            assert_eq!(n.eval(&[i & 2 != 0, i & 1 != 0]).unwrap(), [want]);
        }
        let n = p.to_circuit("pick", circuit::FUEL).unwrap().netlist;
        assert_eq!(n.inputs, ["s", "xs0", "xs1"]);
        assert_eq!(n.eval(&[true, true, false]).unwrap(), [true]);
        assert_eq!(n.eval(&[false, true, false]).unwrap(), [false]);
    }

    #[test]
    fn lambdas_count_for_the_function_that_wrote_them() {
        let p = load(
            "c",
            "(defun g (x y) (funcall (lambda (p q) (xor p q)) x y))
             (defun main (a b) (mapcar (lambda (z) (and z a)) (list (g a b))))",
        )
        .unwrap();
        let e = p.to_circuit("main", circuit::FUEL).unwrap();
        let (n, labels) = (&e.netlist, &e.owner);
        let mut got: Vec<&str> = n.defs.iter().filter_map(|(s, _)| labels.get(s).map(String::as_str)).collect();
        got.sort();
        got.dedup();
        assert_eq!(got, ["g", "main"]);
    }

    #[test]
    fn any_function_can_be_compiled_alone() {
        let src = "(defun full-adder (a b c) (declare (outputs s co)) (list (xor a b c) (or (and a b) (and c (xor a b)))))
                   (defun main (x y) (first (full-adder x y nil)))";
        let p = load("c", src).unwrap();
        let n = p.to_circuit("full-adder", circuit::FUEL).unwrap().netlist;
        assert_eq!((n.inputs.len(), n.outputs.clone()), (3, vec!["s".to_string(), "co".to_string()]));
        assert!(p.to_circuit("nope", 1000).is_err());
    }
}
