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

// Syntax highlighting for the editor: Common Lisp and the netlist language.
// Produces HTML for a <pre> drawn underneath a transparent <textarea>.

const SPECIAL = new Set([
  "defun", "defparameter", "defvar", "lambda", "let", "let*", "if", "cond", "when",
  "unless", "progn", "quote", "function", "declare",
]);
// Logic: these become gates when their arguments are circuit inputs.
const GATES = new Set(["and", "or", "not", "null", "xor", "nand", "nor", "xnor", "eq", "eql", "equal"]);
const BUILTINS = new Set([
  "+", "-", "*", "1+", "1-", "mod", "rem", "floor", "truncate", "max", "min", "abs",
  "=", "<", ">", "<=", ">=", "/=", "zerop", "plusp", "minusp", "evenp", "oddp",
  "cons", "car", "cdr", "first", "rest", "second", "third", "nth", "nthcdr", "subseq",
  "last", "butlast", "length", "list", "append", "reverse", "consp", "atom", "listp",
  "numberp", "symbolp", "functionp", "funcall", "apply", "mapcar", "reduce",
]);
const LAMBDA_KEYWORDS = new Set(["&optional", "&rest", "&body"]);

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const span = (cls, text, style = "") => `<span class="${cls}"${style ? ` style="${style}"` : ""}>${esc(text)}</span>`;

const LISP_TOKEN = /(;[^\n]*|#\|[\s\S]*?(?:\|#|$))|("(?:[^"\\]|\\.)*"?)|(#'|')|([()])|([^\s()'";]+)|(\s+)/y;

/** Highlight Lisp. `colorOf(name)` gives the region colour of a defun (or null). */
export function highlightLisp(text, colorOf = () => null) {
  let out = "";
  let depth = 0;
  let prev = "";
  LISP_TOKEN.lastIndex = 0;
  let m;
  while (LISP_TOKEN.lastIndex < text.length && (m = LISP_TOKEN.exec(text))) {
    const [tok, comment, str, quote, paren, atom, ws] = m;
    if (comment) out += span("c-comment", tok);
    else if (str) out += span("c-string", tok);
    else if (quote) out += span("c-quote", tok);
    else if (paren === "(") out += span(`c-paren p${depth++ % 6}`, tok);
    else if (paren === ")") out += span(`c-paren p${(depth = Math.max(0, depth - 1)) % 6}`, tok);
    else if (ws) out += tok;
    else if (atom) {
      const a = atom.toLowerCase();
      if (prev === "defun" || prev === "defparameter" || prev === "defvar") {
        const c = colorOf(a);
        out += span("c-defname", tok, c ? `color:${c};border-bottom:2px solid ${c}` : "");
      } else if (SPECIAL.has(a)) out += span("c-special", tok);
      else if (GATES.has(a)) out += span("c-gate", tok);
      else if (LAMBDA_KEYWORDS.has(a)) out += span("c-lambdakw", tok);
      else if (a === "t" || a === "nil") out += span("c-const", tok);
      else if (/^[+-]?\d+$/.test(a)) out += span("c-number", tok);
      else if (BUILTINS.has(a)) out += span("c-builtin", tok);
      else out += esc(tok);
      prev = a;
      continue;
    }
    if (!ws) prev = "";
  }
  return out + "\n";
}

const NET_OPS = new Set(["and", "or", "xor", "nand", "nor", "xnor", "not", "buf"]);

export function highlightNetlist(text) {
  return text
    .split("\n")
    .map((line) => {
      const hash = line.indexOf("#");
      const code = hash >= 0 ? line.slice(0, hash) : line;
      const comment = hash >= 0 ? span("c-comment", line.slice(hash)) : "";
      const body = code.replace(/[^\s()=]+|[()=]|\s+/g, (w) => {
        if (w === "input" || w === "output") return span("c-special", w);
        if (NET_OPS.has(w)) return span("c-gate", w);
        if (w === "0" || w === "1") return span("c-number", w);
        if (w === "(" || w === ")" || w === "=") return span("c-paren p0", w);
        return esc(w);
      });
      return body + comment;
    })
    .join("\n") + "\n";
}
