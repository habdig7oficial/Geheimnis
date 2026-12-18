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

//! Developer tasks, run through cargo aliases in `.cargo/config.toml`.
//!
//! `cargo web [--port N] [--no-open] [--build-only]` builds `crates/gh-web` to
//! WebAssembly with wasm-pack, and the browser's Lisp (ECL, with
//! `ecl/build.sh`, when missing or out of date; it needs Emscripten), serves
//! `web/` on localhost and opens it in the browser. With `--build-only` it
//! stops after the build, leaving a complete static site in `web/` (used by
//! the GitHub Pages workflow).

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("web") => web(&args[1..]),
        _ => {
            eprintln!("usage: cargo web [--port N] [--no-open] [--build-only]");
            exit(2);
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("workspace root")
}

fn web(args: &[String]) {
    let mut port: u16 = 8000;
    let mut open = true;
    let mut serve_it = true;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => port = it.next().and_then(|p| p.parse().ok()).unwrap_or_else(|| die("--port needs a number")),
            "--no-open" => open = false,
            "--build-only" => serve_it = false,
            other => die(&format!("unknown option {other}")),
        }
    }
    let root = root();

    eprintln!("building crates/gh-web with wasm-pack…");
    let status = Command::new("wasm-pack")
        .current_dir(&root)
        .args(["build", "crates/gh-web", "--target", "web", "--release", "--out-dir", "../../web/pkg"])
        .status()
        .unwrap_or_else(|e| die(&format!("could not run wasm-pack ({e}); install it with `cargo install wasm-pack`")));
    if !status.success() {
        die("wasm-pack build failed");
    }
    for f in [".gitignore", "package.json", "README.md"] {
        let _ = std::fs::remove_file(root.join("web/pkg").join(f));
    }
    browser_lisp(&root);
    offer_source(&root);

    let dir = root.join("web");
    if !serve_it {
        eprintln!("static site ready in {}", dir.display());
        return;
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| die(&format!("port {port}: {e}")));
    let url = format!("http://localhost:{port}/");
    eprintln!("serving {} at {url}  (Ctrl-C to stop)", dir.display());
    if open {
        let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
        let _ = Command::new(opener).arg(&url).spawn();
    }
    for stream in listener.incoming().flatten() {
        if let Err(e) = serve(stream, &dir) {
            eprintln!("request error: {e}");
        }
    }
}

/// The browser's Common Lisp: ECL in WebAssembly (`web/ecl/`, rebuilt by
/// `ecl/build.sh` when its inputs changed) and the elaborator it loads.
fn browser_lisp(root: &Path) {
    std::fs::copy(root.join("lisp/elaborate.lisp"), root.join("web/elaborate.lisp"))
        .unwrap_or_else(|e| die(&format!("copying lisp/elaborate.lisp: {e}")));
    let built = |p: &str| std::fs::metadata(root.join(p)).and_then(|m| m.modified()).ok();
    let wasm = built("web/ecl/geheimnis-ecl.wasm");
    let stale = match wasm {
        None => true,
        Some(w) => ["ecl/geheimnis_ecl.c", "ecl/build.sh"].iter().any(|i| built(i).is_some_and(|t| t > w)),
    };
    if !stale {
        return;
    }
    eprintln!("building the browser's Lisp (ECL → WebAssembly) with ecl/build.sh…");
    let status = Command::new("sh")
        .current_dir(root)
        .arg("ecl/build.sh")
        .status()
        .unwrap_or_else(|e| die(&format!("could not run ecl/build.sh: {e}")));
    if !status.success() {
        die("ecl/build.sh failed: the browser's Lisp needs Emscripten (emcc) on the PATH");
    }
}

/// AGPL-3.0-or-later: whoever uses the page gets the compiler (as WebAssembly)
/// and must be offered its Corresponding Source from the same place. Put next
/// to the page: the license, an archive of this exact source, and where it
/// came from (`build-info.json`, read by the page).
fn offer_source(root: &Path) {
    let web = root.join("web");
    std::fs::copy(root.join("LICENSE"), web.join("LICENSE.txt")).unwrap_or_else(|e| die(&format!("copying LICENSE: {e}")));

    let index = std::env::temp_dir().join(format!("geheimnis-source-index-{}", std::process::id()));
    let run = |args: &[&str], temp_index: bool| -> Option<String> {
        let mut cmd = Command::new("git");
        cmd.current_dir(root).args(args);
        if temp_index {
            cmd.env("GIT_INDEX_FILE", &index);
        }
        let out = cmd.output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let git = |args: &[&str]| run(args, false);
    // Archive the working tree exactly as it is (committed or not, minus
    // .gitignore'd files), via a throwaway index so the real one is untouched.
    let dirty = git(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    let tree = run(&["read-tree", "--empty"], true)
        .and_then(|_| run(&["add", "-A", "."], true))
        .and_then(|_| run(&["write-tree"], true));
    let _ = std::fs::remove_file(&index);
    let archive = tree
        .and_then(|t| git(&["archive", "--format=tar.gz", "--prefix=geheimnis/", "-o", "web/source.tar.gz", &t]))
        .is_some();
    if !archive {
        eprintln!("warning: could not archive the source with git; the page will only link to the repository");
        let _ = std::fs::remove_file(web.join("source.tar.gz"));
    }

    // On GitHub Actions these name the repository and commit being deployed.
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let repository = match (env("GITHUB_SERVER_URL"), env("GITHUB_REPOSITORY")) {
        (Some(server), Some(repo)) => Some(format!("{server}/{repo}")),
        _ => git(&["remote", "get-url", "origin"]).map(|u| https_url(&u)),
    };
    let commit = env("GITHUB_SHA").or_else(|| git(&["rev-parse", "HEAD"]));
    let json = |v: &Option<String>| v.as_ref().map_or("null".to_string(), |s| format!("{:?}", s));
    let info = format!(
        "{{\n  \"license\": \"AGPL-3.0-or-later\",\n  \"repository\": {},\n  \"commit\": {},\n  \"uncommitted_changes\": {},\n  \"archive\": {}\n}}\n",
        json(&repository),
        json(&commit),
        dirty,
        if archive { "\"source.tar.gz\"" } else { "null" },
    );
    std::fs::write(web.join("build-info.json"), info).unwrap_or_else(|e| die(&format!("writing build-info.json: {e}")));
}

/// `git@github.com:user/repo.git` -> `https://github.com/user/repo`.
fn https_url(u: &str) -> String {
    let u = u.trim_end_matches(".git");
    match u.strip_prefix("git@") {
        Some(rest) => format!("https://{}", rest.replacen(':', "/", 1)),
        None => u.to_string(),
    }
}

/// Minimal static file server: GET only, files under `dir` only.
fn serve(mut stream: TcpStream, dir: &Path) -> std::io::Result<()> {
    let mut line = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    reader.read_line(&mut line)?;
    // Drain headers.
    let mut h = String::new();
    while reader.read_line(&mut h)? > 2 {
        h.clear();
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let path = target.split(['?', '#']).next().unwrap_or("/");
    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() || rel.ends_with('/') { format!("{rel}index.html") } else { rel.to_string() };

    let safe = method == "GET" && !rel.split('/').any(|c| c == ".." || c.contains('\\'));
    let file = dir.join(&rel);
    let (status, mime, body) = match (safe, std::fs::read(&file)) {
        (true, Ok(body)) => ("200 OK", mime(&rel), body),
        (false, _) => ("400 Bad Request", "text/plain", b"bad request".to_vec()),
        (true, Err(_)) => ("404 Not Found", "text/plain", b"not found".to_vec()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "gz" => "application/gzip",
        "js" => "text/javascript",
        "wasm" => "application/wasm",
        "mjs" => "text/javascript",
        "lisp" => "text/plain; charset=utf-8",
        "tgz" => "application/gzip",
        "css" => "text/css",
        "json" => "application/json",
        "ts" => "text/plain",
        _ => "application/octet-stream",
    }
}

fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    exit(1)
}
