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

//! Reference interpreter: Common Lisp semantics (call-by-value, lexical scope,
//! `nil` is false and the empty list, everything else is true), with proper
//! tail calls. It is a CEK-style machine with an explicit continuation stack,
//! so Lisp recursion never uses the Rust (or browser) stack.
//!
//! The same machine elaborates circuits: a value may be a *wire*, a bit only
//! known when the circuit runs. Gates (`and or not xor nand nor xnor eq`) on
//! wires create gates in [`Gates`], and an `if` on a wire evaluates both
//! branches and merges them with multiplexers.

use crate::ast::*;
use crate::diag::Diagnostic;
use crate::gates::{Bit, Gates, WireId};
use crate::prim::{Prim, NIL, T};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;

/// Pending (non-tail) calls allowed before giving up; bounds memory use.
pub const MAX_DEPTH: usize = 1_000_000;

#[derive(Clone)]
pub enum Value<'a> {
    Int(i64),
    T,
    Nil,
    Sym(Rc<str>),
    Pair(Rc<(Value<'a>, Value<'a>)>),
    Closure(Rc<Closure<'a>>),
    Prim(Prim),
    /// A bit computed by the circuit being built.
    Wire(WireId),
}

pub struct Closure<'a> {
    params: &'a LambdaList,
    body: &'a Expr,
    env: Env<'a>,
    /// The `defun` this lambda is (if any).
    name: Option<&'a str>,
    /// The `defun` whose code this lambda belongs to: gates it creates are
    /// attributed to that function.
    owner: Option<&'a str>,
}

type Env<'a> = Option<Rc<Frame<'a>>>;

struct Frame<'a> {
    name: &'a str,
    value: Value<'a>,
    next: Env<'a>,
}

fn bind<'a>(env: Env<'a>, name: &'a str, value: Value<'a>) -> Env<'a> {
    Some(Rc::new(Frame { name, value, next: env }))
}

fn cons<'a>(a: Value<'a>, b: Value<'a>) -> Value<'a> {
    Value::Pair(Rc::new((a, b)))
}

fn bool_value<'a>(b: bool) -> Value<'a> {
    if b { Value::T } else { Value::Nil }
}

impl fmt::Display for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::T => f.write_str("T"),
            Value::Nil => f.write_str("NIL"),
            Value::Sym(s) => f.write_str(&s.to_uppercase()),
            Value::Pair(_) => {
                f.write_str("(")?;
                let mut cur = self;
                let mut first = true;
                while let Value::Pair(p) = cur {
                    write!(f, "{}{}", if first { "" } else { " " }, p.0)?;
                    first = false;
                    cur = &p.1;
                }
                if !matches!(cur, Value::Nil) {
                    write!(f, " . {cur}")?;
                }
                f.write_str(")")
            }
            Value::Closure(c) => match c.name {
                Some(n) => write!(f, "#<FUNCTION {}>", n.to_uppercase()),
                None => write!(f, "#<FUNCTION (LAMBDA {})>", c.params.to_string().to_uppercase()),
            },
            Value::Prim(p) => write!(f, "#<FUNCTION {}>", p.name().to_uppercase()),
            Value::Wire(w) => write!(f, "#<WIRE {w}>"),
        }
    }
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl<'a> Value<'a> {
    /// `Some(truth)` for known values, `None` for a wire.
    pub fn truthy(&self) -> Option<bool> {
        match self {
            Value::Nil => Some(false),
            Value::Wire(_) => None,
            _ => Some(true),
        }
    }

    /// T, NIL or a wire, as a bit.
    pub fn as_bit(&self) -> Option<Bit> {
        match self {
            Value::T => Some(Bit::Const(true)),
            Value::Nil => Some(Bit::Const(false)),
            Value::Wire(w) => Some(Bit::Wire(*w)),
            _ => None,
        }
    }

    /// Any value as a generalized boolean: non-nil is true.
    fn truth_bit(&self) -> Bit {
        match self {
            Value::Wire(w) => Bit::Wire(*w),
            v => Bit::Const(!matches!(v, Value::Nil)),
        }
    }

    pub fn from_bit(b: Bit) -> Value<'a> {
        match b {
            Bit::Const(c) => bool_value(c),
            Bit::Wire(w) => Value::Wire(w),
        }
    }

    /// Elements of a proper list.
    pub fn to_vec(&self) -> Option<Vec<Value<'a>>> {
        let mut out = Vec::new();
        let mut cur = self;
        while let Value::Pair(p) = cur {
            out.push(p.0.clone());
            cur = &p.1;
        }
        matches!(cur, Value::Nil).then_some(out)
    }

    fn from_vec(items: Vec<Value<'a>>) -> Value<'a> {
        items.into_iter().rev().fold(Value::Nil, |acc, v| cons(v, acc))
    }

    /// The observable output: an integer, T (1) / NIL (0), or a list of them.
    pub fn observe(&self) -> Result<Vec<u64>, String> {
        let atom = |v: &Value| match v {
            Value::Int(n) => Ok(*n as u64),
            Value::T => Ok(1),
            Value::Nil => Ok(0),
            other => Err(format!("cannot observe {other}: expected an integer, T or NIL")),
        };
        match self {
            Value::Pair(_) => {
                let items = self.to_vec().ok_or_else(|| format!("cannot observe improper list {self}"))?;
                items.iter().map(atom).collect()
            }
            v => Ok(vec![atom(v)?]),
        }
    }
}

fn datum<'a>(d: &Datum) -> Value<'a> {
    match d {
        Datum::Int(n) => Value::Int(*n),
        Datum::Sym(s) if s == NIL => Value::Nil,
        Datum::Sym(s) if s == T => Value::T,
        Datum::Sym(s) => Value::Sym(s.as_str().into()),
        Datum::List(xs) => Value::from_vec(xs.iter().map(datum).collect()),
    }
}

/// Explicit continuation stack frames.
enum Kont<'a> {
    /// Evaluating the function or arguments of `call`.
    Arg { func: Option<Value<'a>>, done: Vec<Value<'a>>, call: &'a Expr, env: Env<'a> },
    If { expr: &'a Expr, env: Env<'a> },
    /// The condition of `expr` was a wire: the then-branch is being evaluated.
    Branch { wire: WireId, expr: &'a Expr, env: Env<'a> },
    /// Both branches of `expr` are being evaluated; this one is the else-branch.
    Merge { wire: WireId, then: Value<'a>, expr: &'a Expr },
    /// Evaluating argument `idx` of the `or` expression `expr`.
    Or { expr: &'a Expr, idx: usize, env: Env<'a> },
    /// An `or` argument was a wire; the rest of the `or` is being evaluated.
    OrWire { wire: WireId, expr: &'a Expr },
    Progn { expr: &'a Expr, idx: usize, env: Env<'a> },
    /// Evaluating binding `idx` of the `let` expression `expr`.
    Let { expr: &'a Expr, idx: usize, inner: Env<'a>, env: Env<'a> },
    /// Computing a global's value; cache it when done.
    Global(&'a str),
    Mapcar { f: Value<'a>, rest: Value<'a>, acc: Vec<Value<'a>>, span: Span },
    /// Evaluating the default of optional parameter `idx` of `clo`.
    Optional { clo: Rc<Closure<'a>>, idx: usize, remaining: VecDeque<Value<'a>>, env: Env<'a> },
    /// Restore the current function when the call below returns.
    Restore(Option<&'a str>),
    Reduce { f: Value<'a>, rest: Value<'a>, span: Span },
}

enum State<'a> {
    Eval(&'a Expr, Env<'a>),
    Return(Value<'a>),
}

pub struct Machine<'a> {
    globals: HashMap<&'a str, &'a Expr>,
    cache: HashMap<&'a str, Value<'a>>,
    /// `defun` lambdas, by address, to their names.
    defuns: HashMap<*const Expr, &'a str>,
    /// The function whose code is running.
    current: Option<&'a str>,
    fuel: u64,
    /// Gates created so far (empty unless some value is a wire).
    pub gates: Gates,
}

impl<'a> Machine<'a> {
    pub fn new(p: &'a Program, fuel: u64) -> Self {
        let globals = p.defs.iter().map(|d| (d.name.name.as_str(), &d.value)).collect();
        let defuns = p
            .defs
            .iter()
            .filter(|d| d.kind == DefKind::Defun)
            .map(|d| (&d.value as *const Expr, d.name.name.as_str()))
            .collect();
        Machine { globals, cache: HashMap::new(), defuns, current: None, fuel, gates: Gates::default() }
    }

    /// Switch the current function, arranging to switch back when the call returns.
    fn switch_to(&mut self, f: Option<&'a str>, stack: &mut Vec<Kont<'a>>) {
        if f == self.current {
            return;
        }
        // In a tail call the frame below already restores the caller's caller.
        let tail = matches!(stack.last(), Some(Kont::Restore(_)));
        if !tail {
            stack.push(Kont::Restore(self.current));
        }
        self.current = f;
        self.gates.enter_function(f, tail);
    }

    /// Bind optional and rest parameters, then run the body.
    fn bind_optional(
        &mut self,
        clo: Rc<Closure<'a>>,
        mut env: Env<'a>,
        mut remaining: VecDeque<Value<'a>>,
        mut idx: usize,
        stack: &mut Vec<Kont<'a>>,
    ) -> State<'a> {
        let ll = clo.params;
        while idx < ll.optional.len() {
            let (x, default) = &ll.optional[idx];
            if let Some(v) = remaining.pop_front() {
                env = bind(env, &x.name, v);
            } else if let Some(d) = default {
                stack.push(Kont::Optional { clo: clo.clone(), idx, remaining, env: env.clone() });
                return State::Eval(d, env);
            } else {
                env = bind(env, &x.name, Value::Nil);
            }
            idx += 1;
        }
        if let Some(r) = &ll.rest {
            env = bind(env, &r.name, Value::from_vec(remaining.into()));
        }
        State::Eval(clo.body, env)
    }

    /// Fuel left after running.
    pub fn fuel(&self) -> u64 {
        self.fuel
    }

    /// Evaluate an expression in the global scope.
    pub fn eval(&mut self, e: &'a Expr) -> Result<Value<'a>, Diagnostic> {
        self.run(State::Eval(e, None), Vec::new())
    }

    /// Apply a function value to arguments (used to call `main`). A non-function
    /// value with no arguments is returned as is.
    pub fn apply(&mut self, f: Value<'a>, args: Vec<Value<'a>>, span: &Span) -> Result<Value<'a>, Diagnostic> {
        match f {
            v @ (Value::Closure(_) | Value::Prim(_)) => {
                let mut stack = Vec::new();
                let start = self.enter(v, args, span, &mut stack)?;
                self.run(start, stack)
            }
            v if args.is_empty() => Ok(v),
            v => Err(Diagnostic::new(span.clone(), format!("{v} is not a function, but inputs were given"))),
        }
    }

    /// The first state of a call.
    fn enter(
        &mut self,
        f: Value<'a>,
        mut args: Vec<Value<'a>>,
        span: &Span,
        stack: &mut Vec<Kont<'a>>,
    ) -> Result<State<'a>, Diagnostic> {
        let err = |m: String| Diagnostic::new(span.clone(), m);
        match f {
            Value::Closure(c) => {
                c.params.check_count(args.len()).map_err(err)?;
                self.switch_to(c.owner, stack);
                let mut env = c.env.clone();
                let mut args: VecDeque<Value<'a>> = args.into();
                for p in &c.params.required {
                    env = bind(env, &p.name, args.pop_front().unwrap());
                }
                Ok(self.bind_optional(c, env, args, 0, stack))
            }
            Value::Prim(p) => {
                p.check_arity(args.len()).map_err(err)?;
                match p {
                    Prim::Funcall => {
                        let f = args.remove(0);
                        self.enter(f, args, span, stack)
                    }
                    Prim::Apply => {
                        let list = args.pop().unwrap();
                        let items = list.to_vec().ok_or_else(|| err(format!("`apply` needs a list, got {list}")))?;
                        self.enter(args.pop().unwrap(), items, span, stack)
                    }
                    Prim::Mapcar => {
                        let list = args.pop().unwrap();
                        let f = args.pop().unwrap();
                        match list {
                            Value::Nil => Ok(State::Return(Value::Nil)),
                            Value::Pair(p) => {
                                stack.push(Kont::Mapcar { f: f.clone(), rest: p.1.clone(), acc: vec![], span: span.clone() });
                                self.enter(f, vec![p.0.clone()], span, stack)
                            }
                            other => Err(err(format!("`mapcar` needs a list, got {other}"))),
                        }
                    }
                    Prim::Reduce => {
                        let list = args.pop().unwrap();
                        let f = args.pop().unwrap();
                        let items = list.to_vec().ok_or_else(|| err(format!("`reduce` needs a list, got {list}")))?;
                        match items.len() {
                            0 => self.enter(f, vec![], span, stack),
                            1 => Ok(State::Return(items[0].clone())),
                            _ => {
                                let Value::Pair(p) = &list else { unreachable!() };
                                let Value::Pair(q) = &p.1 else { unreachable!() };
                                stack.push(Kont::Reduce { f: f.clone(), rest: q.1.clone(), span: span.clone() });
                                self.enter(f, vec![p.0.clone(), q.0.clone()], span, stack)
                            }
                        }
                    }
                    _ => apply_prim(&mut self.gates, p, args).map(State::Return).map_err(err),
                }
            }
            other => Err(err(format!("{other} is not a function")).with_label("called here")),
        }
    }

    fn run(&mut self, mut state: State<'a>, mut stack: Vec<Kont<'a>>) -> Result<Value<'a>, Diagnostic> {
        loop {
            state = match state {
                State::Eval(e, env) => {
                    if self.fuel == 0 {
                        let mut d = Diagnostic::new(e.span.clone(), "out of fuel").with_label("while evaluating this");
                        if !self.gates.nodes.is_empty() {
                            d = d.with_note(
                                "when building a circuit, both branches of an `if` on a circuit input are \
                                 evaluated: a recursion that stops on a circuit input never ends",
                            );
                        }
                        return Err(d);
                    }
                    self.fuel -= 1;
                    if stack.len() >= MAX_DEPTH {
                        return Err(Diagnostic::new(e.span.clone(), "recursion too deep")
                            .with_note(format!("more than {MAX_DEPTH} calls waiting for a result")));
                    }
                    match &e.kind {
                        ExprKind::Int(n) => State::Return(Value::Int(*n)),
                        ExprKind::Var(x) => self.lookup(x, &env, &e.span, &mut stack)?,
                        ExprKind::Quote(d) => State::Return(datum(d)),
                        ExprKind::Lambda(params, body) => {
                            let name = self.defuns.get(&(e as *const Expr)).copied();
                            let owner = name.or(self.current);
                            State::Return(Value::Closure(Rc::new(Closure { params, body, env, name, owner })))
                        }
                        ExprKind::Let(bs, body) => match bs.first() {
                            None => State::Eval(body, env),
                            Some((_, v)) => {
                                stack.push(Kont::Let { expr: e, idx: 0, inner: env.clone(), env: env.clone() });
                                State::Eval(v, env)
                            }
                        },
                        ExprKind::If(c, _, _) => {
                            stack.push(Kont::If { expr: e, env: env.clone() });
                            State::Eval(c, env)
                        }
                        ExprKind::Or(es) | ExprKind::Progn(es) if es.is_empty() => State::Return(Value::Nil),
                        ExprKind::Or(es) => {
                            stack.push(Kont::Or { expr: e, idx: 0, env: env.clone() });
                            State::Eval(&es[0], env)
                        }
                        ExprKind::Progn(es) => {
                            if es.len() > 1 {
                                stack.push(Kont::Progn { expr: e, idx: 0, env: env.clone() });
                            }
                            State::Eval(&es[0], env)
                        }
                        ExprKind::App(f, args) => {
                            stack.push(Kont::Arg { func: None, done: Vec::with_capacity(args.len()), call: e, env: env.clone() });
                            State::Eval(f, env)
                        }
                    }
                }
                State::Return(v) => match stack.pop() {
                    None => return Ok(v),
                    Some(Kont::Restore(f)) => {
                        self.current = f;
                        self.gates.leave_function();
                        State::Return(v)
                    }
                    Some(Kont::Optional { clo, idx, remaining, env }) => {
                        let env = bind(env, &clo.params.optional[idx].0.name, v);
                        self.bind_optional(clo, env, remaining, idx + 1, &mut stack)
                    }
                    Some(Kont::Global(x)) => {
                        self.cache.insert(x, v.clone());
                        State::Return(v)
                    }
                    Some(Kont::If { expr, env }) => {
                        let ExprKind::If(_, then, els) = &expr.kind else { unreachable!() };
                        match v {
                            Value::Wire(w) => {
                                stack.push(Kont::Branch { wire: w, expr, env: env.clone() });
                                State::Eval(then, env)
                            }
                            Value::Nil => State::Eval(els, env),
                            _ => State::Eval(then, env),
                        }
                    }
                    Some(Kont::Branch { wire, expr, env }) => {
                        let ExprKind::If(_, _, els) = &expr.kind else { unreachable!() };
                        stack.push(Kont::Merge { wire, then: v, expr });
                        State::Eval(els, env)
                    }
                    Some(Kont::Merge { wire, then, expr }) => {
                        State::Return(self.merge(wire, then, v, &expr.span, "if")?)
                    }
                    Some(Kont::Or { expr, idx, env }) => {
                        let ExprKind::Or(es) = &expr.kind else { unreachable!() };
                        let last = idx + 1 == es.len();
                        match v {
                            _ if last => State::Return(v),
                            Value::Nil => {
                                stack.push(Kont::Or { expr, idx: idx + 1, env: env.clone() });
                                State::Eval(&es[idx + 1], env)
                            }
                            Value::Wire(w) => {
                                stack.push(Kont::OrWire { wire: w, expr });
                                stack.push(Kont::Or { expr, idx: idx + 1, env: env.clone() });
                                State::Eval(&es[idx + 1], env)
                            }
                            _ => State::Return(v),
                        }
                    }
                    Some(Kont::OrWire { wire, expr }) => {
                        State::Return(self.merge(wire, Value::Wire(wire), v, &expr.span, "or")?)
                    }
                    Some(Kont::Progn { expr, idx, env }) => {
                        let ExprKind::Progn(es) = &expr.kind else { unreachable!() };
                        let next = idx + 1;
                        if next + 1 < es.len() {
                            stack.push(Kont::Progn { expr, idx: next, env: env.clone() });
                        }
                        State::Eval(&es[next], env)
                    }
                    Some(Kont::Let { expr, idx, inner, env }) => {
                        let ExprKind::Let(bs, body) = &expr.kind else { unreachable!() };
                        let inner = bind(inner, &bs[idx].0.name, v);
                        match bs.get(idx + 1) {
                            Some((_, next)) => {
                                stack.push(Kont::Let { expr, idx: idx + 1, inner, env: env.clone() });
                                State::Eval(next, env)
                            }
                            None => State::Eval(body, inner),
                        }
                    }
                    Some(Kont::Arg { mut func, mut done, call, env }) => {
                        let ExprKind::App(_, args) = &call.kind else { unreachable!() };
                        if func.is_none() {
                            func = Some(v);
                        } else {
                            done.push(v);
                        }
                        match args.get(done.len()) {
                            Some(next) => {
                                stack.push(Kont::Arg { func, done, call, env: env.clone() });
                                State::Eval(next, env)
                            }
                            None => self.enter(func.unwrap(), done, &call.span, &mut stack)?,
                        }
                    }
                    Some(Kont::Mapcar { f, rest, mut acc, span }) => {
                        acc.push(v);
                        match rest {
                            Value::Pair(p) => {
                                stack.push(Kont::Mapcar { f: f.clone(), rest: p.1.clone(), acc, span: span.clone() });
                                self.enter(f, vec![p.0.clone()], &span, &mut stack)?
                            }
                            _ => State::Return(Value::from_vec(acc)),
                        }
                    }
                    Some(Kont::Reduce { f, rest, span }) => match rest {
                        Value::Pair(p) => {
                            stack.push(Kont::Reduce { f: f.clone(), rest: p.1.clone(), span: span.clone() });
                            self.enter(f, vec![v, p.0.clone()], &span, &mut stack)?
                        }
                        _ => State::Return(v),
                    },
                },
            };
        }
    }

    /// Combine the two results of a choice made by a wire: bits become
    /// multiplexers, lists are merged element by element.
    fn merge(&mut self, wire: WireId, a: Value<'a>, b: Value<'a>, span: &Span, form: &str) -> Result<Value<'a>, Diagnostic> {
        if let (Some(x), Some(y)) = (a.as_bit(), b.as_bit()) {
            return Ok(Value::from_bit(self.gates.mux(Bit::Wire(wire), x, y)));
        }
        match (&a, &b) {
            (Value::Pair(p), Value::Pair(q)) => {
                let car = self.merge(wire, p.0.clone(), q.0.clone(), span, form)?;
                let cdr = self.merge(wire, p.1.clone(), q.1.clone(), span, form)?;
                Ok(cons(car, cdr))
            }
            (Value::Int(x), Value::Int(y)) if x == y => Ok(a),
            (Value::Sym(x), Value::Sym(y)) if x == y => Ok(a),
            (Value::Prim(x), Value::Prim(y)) if x == y => Ok(a),
            (Value::Closure(x), Value::Closure(y)) if Rc::ptr_eq(x, y) => Ok(a),
            _ => Err(Diagnostic::new(
                span.clone(),
                format!("this `{form}` depends on a circuit input, but its results {a} and {b} cannot be combined"),
            )
            .with_label("decided by a circuit input")
            .with_note("both results must be bits (T, NIL or circuit values), or lists of the same length")),
        }
    }

    fn lookup(&mut self, x: &'a str, env: &Env<'a>, span: &Span, stack: &mut Vec<Kont<'a>>) -> Result<State<'a>, Diagnostic> {
        if x == NIL {
            return Ok(State::Return(Value::Nil));
        }
        if x == T {
            return Ok(State::Return(Value::T));
        }
        let mut cur = env;
        while let Some(f) = cur {
            if f.name == x {
                return Ok(State::Return(f.value.clone()));
            }
            cur = &f.next;
        }
        if let Some(v) = self.cache.get(x) {
            return Ok(State::Return(v.clone()));
        }
        if let Some(&e) = self.globals.get(x) {
            stack.push(Kont::Global(x));
            return Ok(State::Eval(e, None));
        }
        if let Some(p) = Prim::from_name(x) {
            return Ok(State::Return(Value::Prim(p)));
        }
        Err(Diagnostic::new(span.clone(), format!("unbound variable `{x}`")))
    }
}

fn eql<'a>(gates: &mut Gates, a: &Value<'a>, b: &Value<'a>) -> Result<Value<'a>, String> {
    if matches!(a, Value::Wire(_)) || matches!(b, Value::Wire(_)) {
        return match (a.as_bit(), b.as_bit()) {
            (Some(x), Some(y)) => {
                let d = gates.xor(x, y);
                Ok(Value::from_bit(gates.not(d)))
            }
            _ => {
                let other = if a.as_bit().is_some() { b } else { a };
                Err(format!("a circuit value can only be compared with T, NIL or another circuit value, not {other}"))
            }
        };
    }
    Ok(bool_value(match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::T, Value::T) | (Value::Nil, Value::Nil) => true,
        (Value::Sym(x), Value::Sym(y)) => x == y,
        (Value::Pair(x), Value::Pair(y)) => Rc::ptr_eq(x, y),
        (Value::Closure(x), Value::Closure(y)) => Rc::ptr_eq(x, y),
        (Value::Prim(x), Value::Prim(y)) => x == y,
        _ => false,
    }))
}

fn equal<'a>(gates: &mut Gates, a: &Value<'a>, b: &Value<'a>) -> Result<Value<'a>, String> {
    match (a, b) {
        (Value::Pair(x), Value::Pair(y)) => {
            let car = equal(gates, &x.0, &y.0)?;
            let cdr = equal(gates, &x.1, &y.1)?;
            let (c, d) = (car.truth_bit(), cdr.truth_bit());
            Ok(Value::from_bit(gates.and(c, d)))
        }
        _ => eql(gates, a, b),
    }
}

fn apply_prim<'a>(gates: &mut Gates, p: Prim, args: Vec<Value<'a>>) -> Result<Value<'a>, String> {
    use Prim::*;
    let name = p.name();
    let int = |v: &Value| match v {
        Value::Int(n) => Ok(*n),
        Value::Wire(_) => Err(format!("`{name}` needs integers, got a circuit value {v} (circuit values are bits: use logic gates)")),
        other => Err(format!("`{name}` needs integers, got {other}")),
    };
    let overflow = || format!("integer overflow in `{name}`");
    let ints = || args.iter().map(int).collect::<Result<Vec<i64>, String>>();
    let list = |v: &Value<'a>| v.to_vec().ok_or_else(|| format!("`{name}` needs a list, got {v}"));
    let compare = |ok: fn(i64, i64) -> bool| -> Result<Value<'a>, String> {
        let xs = ints()?;
        Ok(bool_value(xs.windows(2).all(|w| ok(w[0], w[1]))))
    };
    let car = |v: &Value<'a>| match v {
        Value::Pair(p) => Ok(p.0.clone()),
        Value::Nil => Ok(Value::Nil),
        other => Err(format!("`{name}` needs a list, got {other}")),
    };
    let cdr = |v: &Value<'a>| match v {
        Value::Pair(p) => Ok(p.1.clone()),
        Value::Nil => Ok(Value::Nil),
        other => Err(format!("`{name}` needs a list, got {other}")),
    };
    Ok(match p {
        Add => Value::Int(ints()?.into_iter().try_fold(0i64, |a, b| a.checked_add(b)).ok_or_else(overflow)?),
        Mul => Value::Int(ints()?.into_iter().try_fold(1i64, |a, b| a.checked_mul(b)).ok_or_else(overflow)?),
        Sub => {
            let xs = ints()?;
            if xs.len() == 1 {
                Value::Int(xs[0].checked_neg().ok_or_else(overflow)?)
            } else {
                Value::Int(xs[1..].iter().try_fold(xs[0], |a, &b| a.checked_sub(b)).ok_or_else(overflow)?)
            }
        }
        Inc => Value::Int(int(&args[0])?.checked_add(1).ok_or_else(overflow)?),
        Dec => Value::Int(int(&args[0])?.checked_sub(1).ok_or_else(overflow)?),
        Mod | Rem | Floor | Truncate => {
            let (a, b) = (int(&args[0])?, int(&args[1])?);
            if b == 0 {
                return Err(format!("division by zero in `{name}`"));
            }
            let q = a.checked_div(b).ok_or_else(overflow)?;
            let floor = if a % b != 0 && ((a < 0) != (b < 0)) { q - 1 } else { q };
            Value::Int(match p {
                Truncate => q,
                Floor => floor,
                Rem => a % b,
                _ => a - b * floor,
            })
        }
        Max => Value::Int(ints()?.into_iter().max().unwrap()),
        Min => Value::Int(ints()?.into_iter().min().unwrap()),
        Abs => Value::Int(int(&args[0])?.checked_abs().ok_or_else(overflow)?),
        NumEq => compare(|a, b| a == b)?,
        Lt => compare(|a, b| a < b)?,
        Gt => compare(|a, b| a > b)?,
        Le => compare(|a, b| a <= b)?,
        Ge => compare(|a, b| a >= b)?,
        Ne => {
            let xs = ints()?;
            bool_value(xs.iter().enumerate().all(|(i, x)| !xs[i + 1..].contains(x)))
        }
        Zerop => bool_value(int(&args[0])? == 0),
        Plusp => bool_value(int(&args[0])? > 0),
        Minusp => bool_value(int(&args[0])? < 0),
        Evenp => bool_value(int(&args[0])? % 2 == 0),
        Oddp => bool_value(int(&args[0])? % 2 != 0),
        Not => {
            let b = args[0].truth_bit();
            Value::from_bit(gates.not(b))
        }
        Xor | Nand | Nor | Xnor => {
            let bits: Vec<Bit> = args.iter().map(Value::truth_bit).collect();
            let f: fn(&mut Gates, Bit, Bit) -> Bit = match p {
                Xor | Xnor => Gates::xor,
                Nand => Gates::and,
                _ => Gates::or,
            };
            let r = bits[1..].iter().fold(bits[0], |a, &b| f(gates, a, b));
            Value::from_bit(if p == Xor { r } else { gates.not(r) })
        }
        Eq | Eql => eql(gates, &args[0], &args[1])?,
        Equal => equal(gates, &args[0], &args[1])?,
        Cons => {
            let mut it = args.into_iter();
            cons(it.next().unwrap(), it.next().unwrap())
        }
        Car => car(&args[0])?,
        Cdr => cdr(&args[0])?,
        Second => car(&cdr(&args[0])?)?,
        Third => car(&cdr(&cdr(&args[0])?)?)?,
        Nth => {
            let n = int(&args[0])?;
            if n < 0 {
                return Err(format!("`nth` needs a non-negative index, got {n}"));
            }
            let mut cur = args[1].clone();
            for _ in 0..n {
                cur = cdr(&cur)?;
            }
            car(&cur)?
        }
        Nthcdr => {
            let n = int(&args[0])?;
            if n < 0 {
                return Err(format!("`nthcdr` needs a non-negative index, got {n}"));
            }
            let mut cur = args[1].clone();
            for _ in 0..n {
                cur = cdr(&cur)?;
            }
            cur
        }
        Subseq => {
            let items = list(&args[0])?;
            let start = int(&args[1])?;
            let end = match args.get(2) {
                None | Some(Value::Nil) => items.len() as i64,
                Some(e) => int(e)?,
            };
            if start < 0 || end < start || end > items.len() as i64 {
                return Err(format!("`subseq` bounds {start}..{end} are outside a list of length {}", items.len()));
            }
            Value::from_vec(items[start as usize..end as usize].to_vec())
        }
        Last => {
            let items = list(&args[0])?;
            Value::from_vec(items.last().cloned().into_iter().collect())
        }
        Butlast => {
            let items = list(&args[0])?;
            let n = match args.get(1) {
                Some(v) => int(v)?,
                None => 1,
            };
            if n < 0 {
                return Err(format!("`butlast` needs a non-negative count, got {n}"));
            }
            let keep = items.len().saturating_sub(n as usize);
            Value::from_vec(items[..keep].to_vec())
        }
        Length => Value::Int(list(&args[0])?.len() as i64),
        List => Value::from_vec(args),
        Append => {
            let n = args.len();
            let mut items = Vec::new();
            let mut tail = Value::Nil;
            for (i, a) in args.iter().enumerate() {
                if i + 1 == n {
                    tail = a.clone();
                } else {
                    items.extend(list(a)?);
                }
            }
            items.into_iter().rev().fold(tail, |acc, v| cons(v, acc))
        }
        Reverse => Value::from_vec(list(&args[0])?.into_iter().rev().collect()),
        Consp => bool_value(matches!(args[0], Value::Pair(_))),
        Atom => bool_value(!matches!(args[0], Value::Pair(_))),
        Listp => bool_value(matches!(args[0], Value::Pair(_) | Value::Nil)),
        Numberp => bool_value(matches!(args[0], Value::Int(_))),
        Symbolp => bool_value(matches!(args[0], Value::Sym(_) | Value::T | Value::Nil)),
        Functionp => bool_value(matches!(args[0], Value::Closure(_) | Value::Prim(_))),
        Funcall | Apply | Mapcar | Reduce => unreachable!("handled by the machine"),
    })
}

/// A program input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    Int(i64),
    Bool(bool),
}

impl std::str::FromStr for Arg {
    type Err = String;
    fn from_str(s: &str) -> Result<Arg, String> {
        match s.to_ascii_lowercase().as_str() {
            "t" => Ok(Arg::Bool(true)),
            "nil" => Ok(Arg::Bool(false)),
            n => n.parse().map(Arg::Int).map_err(|_| format!("input {s:?} is not an integer, t or nil")),
        }
    }
}

/// Run `main` with inputs.
pub fn run_main<'a>(p: &'a Program, inputs: &[Arg], fuel: u64) -> Result<Value<'a>, Diagnostic> {
    let main = p.get("main").ok_or_else(|| Diagnostic::new(0..0, "no `main` definition"))?;
    let mut m = Machine::new(p, fuel);
    let f = m.eval(&main.value)?;
    let args = inputs
        .iter()
        .map(|a| match *a {
            Arg::Int(n) => Value::Int(n),
            Arg::Bool(b) => bool_value(b),
        })
        .collect();
    m.apply(f, args, &main.name.span)
}
