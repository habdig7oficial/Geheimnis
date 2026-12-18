// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The browser's Common Lisp: ECL compiled to WebAssembly (web/ecl/, built by
// ecl/build.sh), running the elaborator lisp/elaborate.lisp, the same file
// the command-line tool runs in a native ECL or SBCL.
//
//   const lisp = await createLisp(elaboratorSource);
//   await lisp.netlist(src, "main")   -> { ok, text }   annotated netlist, or the error
//   await lisp.run(src, "main", args) -> { ok, text }   the value, printed
//
// A program that exhausts the engine's stack kills the WebAssembly instance;
// the next call starts a fresh one.

/** Deepest DEFUN nesting allowed: below what the browser's stack holds. */
const MAX_DEPTH = 600;

export async function createLisp(elaborator, loadModule = () => import("./ecl/geheimnis-ecl.mjs")) {
  const { default: createEcl } = await loadModule();
  let ecl = null;

  async function start() {
    const M = await createEcl({ print: () => {}, printErr: () => {} });
    if (M._gh_boot() !== 0) throw new Error("ECL did not start");
    const call = (fn, text) => {
      const p = M.stringToNewUTF8(text);
      try {
        const r = M[fn](p);
        const s = M.UTF8ToString(r);
        M._free(r);
        return s;
      } finally {
        M._free(p);
      }
    };
    const loaded = call("_gh_load", elaborator + `\n(setf geheimnis-circuit:*max-depth* ${MAX_DEPTH})\n`);
    if (!loaded.startsWith("ok")) throw new Error("the elaborator did not load: " + loaded);
    return call;
  }

  async function serve(line, src) {
    if (!ecl) ecl = await start();
    let answer;
    try {
      answer = ecl("_gh_serve", line + "\n" + src);
    } catch (e) {
      ecl = null; // the instance is dead: start a new one next time
      const deep = /call stack|out of bounds|stack/i.test(String(e && e.message));
      return {
        ok: false,
        text: deep
          ? "the program recursed deeper than the browser's stack allows (does a recursion never end?)"
          : "the Lisp stopped: " + (e && e.message),
      };
    }
    const nl = answer.indexOf("\n");
    const head = nl < 0 ? answer : answer.slice(0, nl);
    const text = nl < 0 ? "" : answer.slice(nl + 1);
    return { ok: head === "ok", text: head === "ok" ? text.replace(/\n$/, "") : text };
  }

  const word = (s) => {
    if (!s || /\s/.test(s)) throw new Error(`${JSON.stringify(s)} is not a function name or argument`);
    return s;
  };
  ecl = await start();
  return {
    netlist: (src, entry = "main") => serve(`netlist ${word(entry)}`, src),
    run: (src, entry = "main", args = []) => serve(["run", word(entry), ...args.map(word)].join(" "), src),
    functions: async (src) => {
      const r = await serve("functions", src);
      return r.ok ? r.text.split("\n").filter(Boolean) : [];
    },
  };
}

/** Does the text look like Lisp (its first non-comment character is `(`)? */
export function looksLikeLisp(text) {
  const t = text.replace(/#\|[\s\S]*?\|#/g, "").replace(/;[^\n]*/g, "").trimStart();
  return t.startsWith("(");
}
