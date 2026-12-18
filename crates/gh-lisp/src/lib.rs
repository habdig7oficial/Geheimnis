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

//! Common Lisp front end: Geheimnis programs are real Common Lisp, run by an
//! installed Lisp (ECL or SBCL) with the elaborator `lisp/elaborate.lisp`,
//! which this crate carries inside the binary. The Lisp answers with a
//! netlist annotated with the `defun` behind each gate ([`gh_netlist::Annotated`]).
//!
//! Which Lisp: `$GEHEIMNIS_LISP` (a command such as `sbcl` or
//! `/usr/local/bin/ecl`), else `ecl`, else `sbcl` from the `PATH`.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The elaborator, shared with the browser and the ASDF system.
pub const ELABORATOR: &str = include_str!("../../../lisp/elaborate.lisp");

/// Inputs an entry function's `&rest` list gets (`*rest-inputs*` in the elaborator).
pub const REST_INPUTS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ecl,
    Sbcl,
}

/// An installed Common Lisp.
#[derive(Debug, Clone)]
pub struct Lisp {
    pub command: String,
    pub kind: Kind,
}

impl Lisp {
    /// `$GEHEIMNIS_LISP`, else `ecl`, else `sbcl`.
    pub fn find() -> Result<Lisp, String> {
        if let Ok(command) = std::env::var("GEHEIMNIS_LISP") {
            let name = std::path::Path::new(&command).file_name().map(|n| n.to_string_lossy().to_lowercase());
            let kind = if name.is_some_and(|n| n.contains("sbcl")) { Kind::Sbcl } else { Kind::Ecl };
            return Ok(Lisp { command, kind });
        }
        for (command, kind) in [("ecl", Kind::Ecl), ("sbcl", Kind::Sbcl)] {
            let ok = Command::new(command)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if ok {
                return Ok(Lisp { command: command.to_string(), kind });
            }
        }
        Err("no Common Lisp found: Geheimnis runs programs with ECL or SBCL. \
             Install one (e.g. `brew install ecl`) or set GEHEIMNIS_LISP to its command."
            .into())
    }

    /// Send the elaborator a request (see `serve` in `lisp/elaborate.lisp`):
    /// a first line `<command> <words>...`, then the program.
    pub fn serve(&self, request_line: &str, program: &str) -> Result<String, String> {
        let script = Script::new()?;
        let mut cmd = Command::new(&self.command);
        match self.kind {
            Kind::Sbcl => cmd.args(["--script"]).arg(&script.path),
            Kind::Ecl => cmd.args(["--norc", "--shell"]).arg(&script.path),
        };
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run {}: {e}", self.command))?;
        let request = format!("{request_line}\n{program}");
        let mut stdin = child.stdin.take().unwrap();
        let writer = std::thread::spawn(move || stdin.write_all(request.as_bytes()));
        let out = child.wait_with_output().map_err(|e| format!("{}: {e}", self.command))?;
        let _ = writer.join();
        let stdout = String::from_utf8_lossy(&out.stdout);
        // The answer starts at a line "ok" or "error"; a Lisp may print
        // banners or loading notes before it.
        let mut lines = stdout.split_inclusive('\n');
        let mut answer: Option<(bool, String)> = None;
        for line in lines.by_ref() {
            match line.trim_end() {
                "ok" => answer = Some((true, String::new())),
                "error" => answer = Some((false, String::new())),
                _ => continue,
            }
            break;
        }
        match answer {
            Some((ok, _)) => {
                let body: String = lines.collect();
                if ok { Ok(body) } else { Err(body.trim_end().to_string()) }
            }
            None => Err(format!(
                "{} did not answer the elaborator's protocol\n{}{}",
                self.command,
                stdout,
                String::from_utf8_lossy(&out.stderr)
            )),
        }
    }

    /// Compile `entry` of a program to an annotated netlist.
    pub fn netlist(&self, program: &str, entry: &str) -> Result<gh_netlist::Annotated, String> {
        let text = self.serve(&format!("netlist {}", word(entry)?), program)?;
        gh_netlist::Annotated::parse(&text).map_err(|e| format!("the elaborator produced a bad netlist: {e}\n{text}"))
    }

    /// Run `entry` on `args` (integers, `t`, `nil`) as plain Lisp; the value, printed.
    pub fn run(&self, program: &str, entry: &str, args: &[String]) -> Result<String, String> {
        let mut line = format!("run {}", word(entry)?);
        for a in args {
            line.push(' ');
            line.push_str(word(a)?);
        }
        Ok(self.serve(&line, program)?.trim_end().to_string())
    }

    /// The program's `defun`s, in source order.
    pub fn functions(&self, program: &str) -> Result<Vec<String>, String> {
        Ok(self.serve("functions", program)?.lines().map(str::to_string).collect())
    }
}

fn word(s: &str) -> Result<&str, String> {
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return Err(format!("{s:?} is not a function name or argument"));
    }
    Ok(s)
}

/// The elaborator plus a call to its entry point, in a temporary file.
struct Script {
    path: PathBuf,
}

impl Script {
    fn new() -> Result<Script, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "geheimnis-elaborate-{}-{}.lisp",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let text = format!("{ELABORATOR}\n(geheimnis-circuit:main)\n");
        std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(Script { path })
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every installed Lisp (the tests skip a Lisp that is missing).
    fn lisps() -> Vec<Lisp> {
        let found: Vec<Lisp> = [("ecl", Kind::Ecl), ("sbcl", Kind::Sbcl)]
            .into_iter()
            .filter(|(c, _)| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success()))
            .map(|(c, kind)| Lisp { command: c.to_string(), kind })
            .collect();
        if found.is_empty() {
            eprintln!("no Common Lisp installed: skipping");
        }
        found
    }

    #[test]
    fn netlists_with_owners() {
        let src = "(defun half (a b) (list (xor a b) (and a b)))
                   (defun main (a b c) (declare (outputs s c1 c2))
                     (destructuring-bind (s1 k1) (half a b)
                       (destructuring-bind (s2 k2) (half s1 c) (list s2 k1 k2))))";
        for l in lisps() {
            let a = l.netlist(src, "main").unwrap();
            assert_eq!(a.netlist.inputs, ["a", "b", "c"], "{:?}", l.kind);
            assert_eq!(a.netlist.outputs, ["s", "c1", "c2"]);
            assert_eq!(a.functions, ["half", "main"]);
            assert_eq!(a.netlist.eval(&[true, true, true]).unwrap(), [true, true, false]);
            assert!(a.owner.values().any(|f| f == "half"));
            assert!(a.within.values().all(|fs| fs.iter().any(|f| f == "main")));
        }
    }

    #[test]
    fn runs_real_common_lisp() {
        let src = "(defun main (n) (loop for i from 1 to n collect (make-list i :initial-element t)))";
        for l in lisps() {
            assert_eq!(l.run(src, "main", &["2".into()]).unwrap(), "((T) (T T))");
            let e = l.run("(defun main () (frob))", "main", &[]).unwrap_err();
            assert!(e.to_uppercase().contains("FROB"), "{e}");
            let e = l.netlist("(defun main (a) (if a 1 2))", "main").unwrap_err();
            assert!(e.contains("cannot be combined"), "{e}");
            assert!(l.run("(defun main (", "main", &[]).unwrap_err().contains("not closed"));
        }
    }

    /// Every `;; expect: args => result` line in `examples/lisp/` holds on
    /// every installed Lisp, and the circuit examples elaborate to netlists.
    #[test]
    fn examples_meet_their_expectations() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lisp");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for l in lisps() {
            let mut checked = 0;
            for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "lisp")) {
                let src = std::fs::read_to_string(f).unwrap();
                for line in src.lines() {
                    let Some((args, want)) = line.strip_prefix(";; expect:").and_then(|r| r.split_once("=>")) else {
                        continue;
                    };
                    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
                    let got = l.run(&src, "main", &args);
                    assert_eq!(got.as_deref(), Ok(want.trim()), "{}: {line}", f.display());
                    checked += 1;
                }
                if src.contains("(declare (outputs") {
                    let n = l.netlist(&src, "main").unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                    assert!(!n.functions.is_empty(), "{}", f.display());
                }
            }
            assert!(checked > 0);
        }
    }
}
