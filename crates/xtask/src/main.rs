//! Developer tasks, run through cargo aliases in `.cargo/config.toml`.
//!
//! `cargo web [--port N] [--no-open]` builds `crates/gh-web` to WebAssembly
//! with wasm-pack, serves `web/` on localhost and opens it in the browser.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("web") => web(&args[1..]),
        _ => {
            eprintln!("usage: cargo web [--port N] [--no-open]");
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
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => port = it.next().and_then(|p| p.parse().ok()).unwrap_or_else(|| die("--port needs a number")),
            "--no-open" => open = false,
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

    let dir = root.join("web");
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
        "js" => "text/javascript",
        "wasm" => "application/wasm",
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
