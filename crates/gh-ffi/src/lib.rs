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

//! C interface to the compiler, designed for the Common Lisp library
//! (`geheimnis.asd`, `lisp/`).
//!
//! Every function takes UTF-8 C strings and returns a newly allocated UTF-8
//! string holding one Lisp form, which the caller must release with
//! [`gh_free`]:
//!
//! ```text
//! (:ok <data>)          ; data uses only keywords, strings, integers, T, NIL, lists
//! (:error "message")
//! ```
//!
//! Programs are Geheimnis Lisp source text, or netlist text (for the circuit
//! functions; `entry` is then ignored). Input bits are strings of `0`/`1`.
//! Panics are caught and reported as errors; nothing unwinds into the caller.

use gh_netlist::{Netlist, Operand};
use gh_syntax::{Arg, Value};
use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::fmt::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

// ---- Plumbing -------------------------------------------------------------------

/// A Lisp string literal.
fn lstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

fn lbool(b: bool) -> &'static str {
    if b { "t" } else { "nil" }
}

fn list<I: IntoIterator<Item = String>>(items: I) -> String {
    format!("({})", items.into_iter().collect::<Vec<_>>().join(" "))
}

/// Read a C string argument (NULL = empty).
fn arg(p: *const c_char) -> Result<String, String> {
    if p.is_null() {
        return Ok(String::new());
    }
    // SAFETY: the caller passes a NUL-terminated string that outlives the call.
    unsafe { CStr::from_ptr(p) }.to_str().map(str::to_string).map_err(|_| "argument is not valid UTF-8".to_string())
}

fn respond(f: impl FnOnce() -> Result<String, String>) -> *mut c_char {
    let text = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(data)) => format!("(:ok {data})"),
        Ok(Err(e)) => format!("(:error {})", lstr(&e)),
        Err(panic) => {
            let msg = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            format!("(:error {})", lstr(&format!("internal compiler error: {msg}")))
        }
    };
    CString::new(text.replace('\0', "")).expect("no interior NUL").into_raw()
}

/// Release a string returned by any `gh_` function.
///
/// # Safety
/// `p` must come from this library and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn gh_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

// ---- Programs -----------------------------------------------------------------

/// Source text to a netlist: Lisp (its function `entry`) or netlist text.
/// Also returns, for Lisp, which function built each signal.
fn netlist(src: &str, entry: &str) -> Result<(Netlist, HashMap<String, String>), String> {
    if gh_syntax::looks_like_lisp(src) {
        let p = gh_syntax::load("program.lisp", src).map_err(|d| d.render(false))?;
        let entry = if entry.is_empty() { "main" } else { entry };
        let e = p.to_circuit(entry, gh_syntax::circuit::FUEL).map_err(|d| d.render(false))?;
        Ok((e.netlist, e.owner))
    } else {
        Ok((Netlist::parse(src).map_err(|e| e.to_string())?, HashMap::new()))
    }
}

fn bits(s: &str, n: usize, default: bool) -> Result<Vec<bool>, String> {
    if s.is_empty() {
        return Ok(vec![default; n]);
    }
    let b: Vec<bool> = s.chars().filter(|c| *c == '0' || *c == '1').map(|c| c == '1').collect();
    if b.len() != n {
        return Err(format!("the circuit has {n} input(s), got {} bit(s)", b.len()));
    }
    Ok(b)
}

fn bool_list(b: &[bool]) -> String {
    list(b.iter().map(|&x| lbool(x).to_string()))
}

fn operand(o: &Operand) -> String {
    match o {
        Operand::Signal(s) => lstr(s),
        Operand::Const(c) => (*c as u8).to_string(),
        Operand::Expr(op, args) => {
            let name = format!("{op:?}").to_lowercase();
            list(std::iter::once(format!(":{name}")).chain(args.iter().map(operand)))
        }
    }
}

/// A value of the reference interpreter as Lisp data. Symbols are written
/// `|NAME|` (read into the caller's data package); functions and circuit
/// wires become strings.
fn value(v: &Value) -> String {
    match v {
        Value::Int(n) => n.to_string(),
        Value::T => "t".into(),
        Value::Nil => "nil".into(),
        Value::Sym(s) => format!("|{}|", s.to_uppercase().replace(['|', '\\'], "")),
        Value::Pair(_) => {
            let mut out = String::from("(");
            let mut cur = v;
            let mut first = true;
            while let Value::Pair(p) = cur {
                if !first {
                    out.push(' ');
                }
                first = false;
                out.push_str(&value(&p.0));
                cur = &p.1;
            }
            if !matches!(cur, Value::Nil) {
                let _ = write!(out, " . {}", value(cur));
            }
            out.push(')');
            out
        }
        other => lstr(&other.to_string()),
    }
}

// ---- Entry points -------------------------------------------------------------

/// Version of the library.
#[no_mangle]
pub extern "C" fn gh_version() -> *mut c_char {
    respond(|| Ok(lstr(env!("CARGO_PKG_VERSION"))))
}

/// How a Lisp program was parsed: `(:ok "tree")`.
#[no_mangle]
pub extern "C" fn gh_ast(src: *const c_char) -> *mut c_char {
    respond(|| {
        let src = arg(src)?;
        let p = gh_syntax::load("program.lisp", &src).map_err(|d| d.render(false))?;
        Ok(lstr(&p.tree()))
    })
}

/// Run function `entry` (default `main`) in the reference interpreter.
/// `args`: whitespace-separated integers, `t` or `nil`.
#[no_mangle]
pub extern "C" fn gh_eval(src: *const c_char, entry: *const c_char, args: *const c_char) -> *mut c_char {
    respond(|| {
        let (src, entry, args) = (arg(src)?, arg(entry)?, arg(args)?);
        let args: Vec<Arg> = args.split_whitespace().map(str::parse).collect::<Result<_, _>>()?;
        let p = gh_syntax::load("program.lisp", &src).map_err(|d| d.render(false))?;
        let entry = if entry.is_empty() { "main" } else { &entry };
        let def = p.get(entry).ok_or_else(|| format!("no definition of `{entry}`"))?;
        let mut m = gh_syntax::eval::Machine::new(&p, 1_000_000_000);
        let render = |d: gh_syntax::Diagnostic| d.render(&p.file, false);
        let f = m.eval(&def.value).map_err(render)?;
        let v = m.apply(f, args.iter().map(|a| match *a {
            Arg::Int(n) => Value::Int(n),
            Arg::Bool(true) => Value::T,
            Arg::Bool(false) => Value::Nil,
        }).collect(), &def.name.span).map_err(render)?;
        Ok(value(&v))
    })
}

/// Compile to a netlist:
/// `(:inputs ("a" ...) :outputs ("s" ...) :signals (("s" (:xor "a" "b")) ...)
///   :functions (("s" . "full-adder") ...) :text "input a b ...")`.
#[no_mangle]
pub extern "C" fn gh_netlist(src: *const c_char, entry: *const c_char) -> *mut c_char {
    respond(|| {
        let (n, owner) = netlist(&arg(src)?, &arg(entry)?)?;
        let signals = list(n.defs.iter().map(|(name, o)| format!("({} {})", lstr(name), operand(o))));
        let mut fs: Vec<_> = owner.iter().collect();
        fs.sort();
        let functions = list(fs.into_iter().map(|(s, f)| format!("({} . {})", lstr(s), lstr(f))));
        Ok(format!(
            "(:inputs {} :outputs {} :signals {signals} :functions {functions} :text {})",
            list(n.inputs.iter().map(|s| lstr(s))),
            list(n.outputs.iter().map(|s| lstr(s))),
            lstr(&n.to_string())
        ))
    })
}

/// Compile to a Game of Life pattern for the given input bits (default: all 1):
/// `(:rle "..." :inputs ("a" ...) :input-values (t ...) :outputs (("s" x0 y0 x1 y1) ...)
///   :settle n :gadgets n :bounds (x0 y0 x1 y1))`.
#[no_mangle]
pub extern "C" fn gh_life(src: *const c_char, entry: *const c_char, inputs: *const c_char) -> *mut c_char {
    respond(|| {
        let (n, _) = netlist(&arg(src)?, &arg(entry)?)?;
        let c = gh_life::compile(&n).map_err(|e| e.to_string())?;
        let b = bits(&arg(inputs)?, n.inputs.len(), true)?;
        let r = c.bbox();
        let probes = list(c.probes.iter().map(|p| {
            format!("({} {} {} {} {})", lstr(&p.name), p.rect.x0, p.rect.y0, p.rect.x1, p.rect.y1)
        }));
        Ok(format!(
            "(:rle {} :inputs {} :input-values {} :outputs {probes} :settle {} :gadgets {} :bounds ({} {} {} {}))",
            lstr(&c.to_rle(&b)),
            list(c.inputs.iter().map(|s| lstr(s))),
            bool_list(&b),
            c.settle,
            c.parts.len(),
            r.x0,
            r.y0,
            r.x1,
            r.y1
        ))
    })
}

/// Compile to Life, simulate it on the given inputs, and read the outputs:
/// `(:outputs (t nil ...) :expected (t nil ...) :generations n)`.
#[no_mangle]
pub extern "C" fn gh_simulate(src: *const c_char, entry: *const c_char, inputs: *const c_char) -> *mut c_char {
    respond(|| {
        let (n, _) = netlist(&arg(src)?, &arg(entry)?)?;
        let c = gh_life::compile(&n).map_err(|e| e.to_string())?;
        let b = bits(&arg(inputs)?, n.inputs.len(), true)?;
        let got = c.run(&b);
        let want = n.eval(&b).map_err(|e| e.to_string())?;
        Ok(format!("(:outputs {} :expected {} :generations {})", bool_list(&got), bool_list(&want), c.settle + 60))
    })
}

/// Simulate every input combination in Life and compare with the netlist:
/// `(:ok t :rows (((t nil) (nil t) (nil t)) ...))`, each row being
/// (inputs simulated expected).
#[no_mangle]
pub extern "C" fn gh_check(src: *const c_char, entry: *const c_char) -> *mut c_char {
    respond(|| {
        let (n, _) = netlist(&arg(src)?, &arg(entry)?)?;
        if n.inputs.len() > 12 {
            return Err(format!("{} inputs: too many combinations to check exhaustively", n.inputs.len()));
        }
        let c = gh_life::compile(&n).map_err(|e| e.to_string())?;
        let k = n.inputs.len();
        let mut ok = true;
        let mut rows = Vec::new();
        for v in 0..1u32 << k {
            let b: Vec<bool> = (0..k).map(|i| v >> (k - 1 - i) & 1 == 1).collect();
            let (got, want) = (c.run(&b), n.eval(&b).map_err(|e| e.to_string())?);
            ok &= got == want;
            rows.push(format!("({} {} {})", bool_list(&b), bool_list(&got), bool_list(&want)));
        }
        Ok(format!("(:ok {} :rows {})", lbool(ok), list(rows)))
    })
}

/// Compile a cyclic tag system (`.cts` text) to a Rule 110 initial condition.
/// `format`: `text` (left/center/right periods) or `rle`.
#[no_mangle]
pub extern "C" fn gh_rule110(cts: *const c_char, idle: u32, format: *const c_char) -> *mut c_char {
    respond(|| {
        let cts = gh_cts::Cts::parse(&arg(cts)?).map_err(|e| e.to_string())?;
        let opts = gh_rule110::Options { idle_cycles: idle as usize, ..Default::default() };
        let p = gh_rule110::compile(&cts, &opts).map_err(|e| e.to_string())?;
        match arg(format)?.as_str() {
            "" | "text" => Ok(lstr(&p.to_text())),
            "rle" => Ok(lstr(&p.to_rle(1, 1))),
            f => Err(format!("unknown format {f:?} (expected text or rle)")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(f: impl FnOnce(&[*const c_char]) -> *mut c_char, args: &[&str]) -> String {
        let owned: Vec<CString> = args.iter().map(|a| CString::new(*a).unwrap()).collect();
        let ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        let p = f(&ptrs);
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        unsafe { gh_free(p) };
        s
    }

    const ADDER: &str = "(defun main (a b c) (declare (outputs s co)) (list (xor a b c) (or (and a b) (and c (xor a b)))))";

    #[test]
    fn netlist_and_life() {
        let r = call(|a| gh_netlist(a[0], a[1]), &[ADDER, ""]);
        assert!(r.starts_with("(:ok (:inputs (\"a\" \"b\" \"c\") :outputs (\"s\" \"co\")"), "{r}");
        assert!(r.contains(":xor") && r.contains(":functions ((\"a\" . \"inputs\")"), "{r}");
        let r = call(|a| gh_life(a[0], a[1], a[2]), &[ADDER, "", "101"]);
        assert!(r.contains(":rle \"x = ") && r.contains(":input-values (t nil t)"), "{r}");
        let r = call(|a| gh_simulate(a[0], a[1], a[2]), &[ADDER, "", "101"]);
        assert!(r.starts_with("(:ok (:outputs (nil t) :expected (nil t)"), "{r}");
        let r = call(|a| gh_check(a[0], a[1]), &["input a\ny = not a\noutput y", ""]);
        assert_eq!(r, "(:ok (:ok t :rows (((nil) (t) (t)) ((t) (nil) (nil)))))");
    }

    #[test]
    fn eval_returns_lisp_data() {
        let src = "(defun main (x) (list x 'sym (cons 1 2) #'car))";
        let r = call(|a| gh_eval(a[0], a[1], a[2]), &[src, "", "nil"]);
        assert_eq!(r, "(:ok (nil |SYM| (1 . 2) \"#<FUNCTION CAR>\"))");
        let r = call(|a| gh_eval(a[0], a[1], a[2]), &["(defun f (n) (* n 2)) (defun main () 0)", "f", "21"]);
        assert_eq!(r, "(:ok 42)");
    }

    #[test]
    fn errors_are_data_not_crashes() {
        let r = call(|a| gh_netlist(a[0], a[1]), &["(defun main (a) (+ a 1))", ""]);
        assert!(r.starts_with("(:error \"Error: `+` needs integers"), "{r}");
        assert_eq!(lstr("say \"hi\" \\ bye"), "\"say \\\"hi\\\" \\\\ bye\"");
        let r = call(|a| gh_life(a[0], a[1], a[2]), &[ADDER, "", "1"]);
        assert_eq!(r, "(:error \"the circuit has 3 input(s), got 1 bit(s)\")");
        let r = call(|a| gh_rule110(a[0], 0, a[1]), &["appendants: 1 | 0\ntape: 1", "text"]);
        assert!(r.starts_with("(:error ") && r.contains("6"), "{r}");
    }

    #[test]
    fn rule110() {
        let cts = "appendants: 111111 | - | 000000 | -\ntape: 1";
        let r = call(|a| gh_rule110(a[0], 3, a[1]), &[cts, "text"]);
        assert!(r.starts_with("(:ok \"# Rule 110 initial condition"), "{}", &r[..80.min(r.len())]);
    }
}
