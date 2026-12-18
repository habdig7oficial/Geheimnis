// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Smoke test for the browser's Lisp (web/ecl, built by ecl/build.sh), in Node:
// the elaborator loads, every example compiles, real Common Lisp runs, errors
// come back as errors, and the garbage collector keeps what the stack holds.
//
//   node ecl/test.mjs

import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createLisp } from "../web/lisp.js";

const root = fileURLToPath(new URL("..", import.meta.url));
const elaborator = readFileSync(root + "lisp/elaborate.lisp", "utf8");
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
};

const lisp = await createLisp(elaborator, () => import("../web/ecl/geheimnis-ecl.mjs"));

for (const f of readdirSync(root + "examples/lisp").filter((f) => f.endsWith(".lisp")).sort()) {
  const src = readFileSync(root + "examples/lisp/" + f, "utf8");
  for (const line of src.split("\n")) {
    const m = line.match(/^;; expect: (.*)=>(.*)$/);
    if (!m) continue;
    const got = await lisp.run(src, "main", m[1].trim().split(/\s+/).filter(Boolean));
    check(got.ok && got.text === m[2].trim(), `${f}: ${m[1].trim()} => ${got.text}`);
  }
  if (src.includes("(declare (outputs")) {
    const r = await lisp.netlist(src, "main");
    check(r.ok && r.text.includes("#@ functions"), `${f}: netlist`);
  }
}

const loopy = "(defun main () (loop for i below 3 collect (make-list i :initial-element 'λ)))";
const r1 = await lisp.run(loopy, "main", []);
check(r1.ok && r1.text === "(NIL (Λ) (Λ Λ))", `loop, make-list, unicode: ${r1.text}`);
const r2 = await lisp.netlist("(defun main (a) (if a 1 2))", "main");
check(!r2.ok && r2.text.includes("cannot be combined"), "IF on a wire with non-bit results is an error");
const r3 = await lisp.run("(defun main () (frob))", "main", []);
check(!r3.ok && r3.text.includes("FROB"), `undefined function: ${r3.text.split("\n")[0]}`);
const r4 = await lisp.run("(defun f (n) (f (1+ n))) (defun main () (f 0))", "main", []);
check(!r4.ok && r4.text.includes("deep"), `runaway recursion is an error: ${r4.text.split("\n")[0]}`);
const r5 = await lisp.run("(defun main () (labels ((g (n) (1+ (g n)))) (g 0)))", "main", []);
check(!r5.ok, `runaway recursion without defun is an error: ${r5.text.split("\n")[0]}`);
const r6 = await lisp.run("(defun main () (+ 1 2))", "main", []);
check(r6.ok && r6.text === "3", "the Lisp works again after that");

// Live data only on the stack while garbage piles up.
const gc =
  "(defun build (n) (if (zerop n) nil (let ((x (make-list 50 :initial-element n)) (junk (make-list 2000)))" +
  " (declare (ignore junk)) (cons (reduce #'+ x) (build (1- n))))))" +
  " (defun main (n) (let ((r 0)) (dotimes (i 20 r) (setf r (reduce #'+ (build n))))))";
const r7 = await lisp.run(gc, "main", ["200"]);
check(r7.ok && r7.text === String((50 * 200 * 201) / 2), `garbage collection under a deep stack: ${r7.text}`);

console.log(failures ? `${failures} failed` : "all passed");
process.exit(failures ? 1 : 0);
