#!/bin/sh
# Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
# Copyright (C) 2026 Mateus Felipe da Silveira Vieira
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Build ECL (Embeddable Common Lisp) for the browser, with the Geheimnis shim
# (ecl/geheimnis_ecl.c), into web/ecl/geheimnis-ecl.{mjs,wasm}.
#
# Needs Emscripten (emcc) and a C compiler. ECL is cross-compiled, which needs
# a native ECL of the same version: the one on the PATH if it matches,
# otherwise this script builds one too. Everything is cached under
# target/ecl/, so later runs only relink the shim.
#
#   ecl/build.sh            build (or relink) web/ecl/
#   ecl/build.sh --test     also run ecl/test.mjs on the result with Node
set -eu

ECL_VERSION=26.5.5
ECL_SHA256=a01a5bcda8c5b73e59dda3494fd13e5fec5db6aa1dad782c3cc3bb57f1633435
ECL_URL="https://ecl.common-lisp.dev/static/files/release/ecl-$ECL_VERSION.tgz"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK="$ROOT/target/ecl"
OUT="$ROOT/web/ecl"
SRC="$WORK/ecl-$ECL_VERSION"
HOST="$WORK/host"      # native ECL, if the PATH has none of this version
WASM="$WORK/wasm"      # ECL's libraries built for wasm32-unknown-emscripten
mkdir -p "$WORK" "$OUT"

command -v emcc >/dev/null || { echo "ecl/build.sh: emcc (Emscripten) is not on the PATH" >&2; exit 1; }

unpack() {
    # A fresh source tree in $SRC (ECL builds in its tree).
    if [ ! -f "$WORK/ecl-$ECL_VERSION.tgz" ]; then
        echo "downloading ECL $ECL_VERSION"
        curl -sSfL "$ECL_URL" -o "$WORK/ecl-$ECL_VERSION.tgz.part"
        mv "$WORK/ecl-$ECL_VERSION.tgz.part" "$WORK/ecl-$ECL_VERSION.tgz"
    fi
    got=$( (sha256sum "$WORK/ecl-$ECL_VERSION.tgz" 2>/dev/null || shasum -a 256 "$WORK/ecl-$ECL_VERSION.tgz") | cut -d' ' -f1)
    [ "$got" = "$ECL_SHA256" ] || { echo "ecl/build.sh: checksum mismatch for ECL $ECL_VERSION" >&2; exit 1; }
    rm -rf "$SRC"
    tar xzf "$WORK/ecl-$ECL_VERSION.tgz" -C "$WORK"
}

# 1. A native ECL of the same version, to run the cross build.
if command -v ecl >/dev/null && [ "$(ecl --version 2>/dev/null)" = "ECL $ECL_VERSION" ]; then
    ECL_TO_RUN=$(command -v ecl)
elif [ -x "$HOST/bin/ecl" ]; then
    ECL_TO_RUN="$HOST/bin/ecl"
else
    echo "building a native ECL $ECL_VERSION (once)"
    unpack
    (cd "$SRC" && ./configure --prefix="$HOST" --disable-shared >"$WORK/host-configure.log" 2>&1 \
        && make -j"$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)" >"$WORK/host-make.log" 2>&1 \
        && make install >"$WORK/host-install.log" 2>&1) \
        || { echo "ecl/build.sh: native ECL build failed, see $WORK/host-*.log" >&2; exit 1; }
    ECL_TO_RUN="$HOST/bin/ecl"
fi
export ECL_TO_RUN

# 2. ECL's libraries for WebAssembly.
if [ ! -f "$WASM/libecl.a" ]; then
    echo "building ECL $ECL_VERSION for WebAssembly (once)"
    unpack
    # GMP builds helper tools for the build machine: give it a native compiler.
    export CC_FOR_BUILD=cc HOST_CC=cc BUILD_CC=cc
    (cd "$SRC" && emconfigure ./configure \
            --host=wasm32-unknown-emscripten \
            --build="$(cc -dumpmachine)" \
            --with-cross-config="$SRC/src/util/wasm32-unknown-emscripten.cross_config" \
            --prefix="$WORK/unused" --disable-shared --with-tcp=no --with-cmp=no \
            >"$WORK/wasm-configure.log" 2>&1 \
        && emmake make -j"$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)" >"$WORK/wasm-make.log" 2>&1) || true
    # The build's last step (linking ECL's own REPL page) fails with this
    # Emscripten; the libraries and headers we need are done by then.
    [ -f "$SRC/build/libecl.a" ] || { echo "ecl/build.sh: wasm ECL build failed, see $WORK/wasm-*.log" >&2; exit 1; }
    rm -rf "$WASM"
    mkdir -p "$WASM"
    cp "$SRC/build/libecl.a" "$SRC/build/libeclgc.a" "$SRC/build/libeclgmp.a" "$WASM/"
    cp -R "$SRC/build/ecl" "$WASM/ecl"
    cp "$SRC/COPYING" "$WASM/COPYING"
fi

# 3. The shim, linked against them.
#    --spill-pointers lets ECL's garbage collector see pointers held in wasm
#    locals; it needs function names (--profiling-funcs) to find the stack
#    pointer. The stack is large because ECL's interpreter uses a lot of it.
echo "linking web/ecl/geheimnis-ecl"
emcc "$ROOT/ecl/geheimnis_ecl.c" -I"$WASM" -L"$WASM" -lecl -leclgc -leclgmp -lm \
    -O3 --profiling-funcs -sBINARYEN_EXTRA_PASSES=--spill-pointers \
    -sSTACK_SIZE=33554432 -DGH_ECL_C_STACK=25165824 \
    -sINITIAL_MEMORY=67108864 -sALLOW_MEMORY_GROWTH=1 \
    -sMODULARIZE=1 -sEXPORT_ES6=1 -sEXPORT_NAME=createEcl -sENVIRONMENT=web,worker,node \
    -sEXPORTED_FUNCTIONS=_gh_boot,_gh_load,_gh_serve,_malloc,_free \
    -sEXPORTED_RUNTIME_METHODS=UTF8ToString,stringToNewUTF8 \
    -o "$OUT/geheimnis-ecl.mjs"
# ECL is LGPL-2.1-or-later: its license and source go with the page.
cp "$WASM/COPYING" "$OUT/ECL-COPYING.txt"
cp "$WORK/ecl-$ECL_VERSION.tgz" "$OUT/ecl-$ECL_VERSION.tgz"
echo "ECL $ECL_VERSION for the browser: $OUT"

if [ "${1:-}" = "--test" ]; then
    node "$ROOT/ecl/test.mjs"
fi
