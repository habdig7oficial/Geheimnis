#!/usr/bin/env sh
# Build the WebAssembly front end into web/pkg, then serve web/ with any static server:
#   scripts/build-web.sh && python3 -m http.server -d web 8000
set -e
cd "$(dirname "$0")/.."
wasm-pack build crates/gh-web --target web --release --out-dir ../../web/pkg
rm -f web/pkg/.gitignore web/pkg/package.json web/pkg/README.md
