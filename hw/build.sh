#!/usr/bin/env sh
# Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
# Copyright (C) 2026 Mateus Felipe da Silveira Vieira
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Builds the Life computer (hw/rtl): a Game of Life engine that runs the
# patterns Geheimnis compiles.
#
#   hw/build.sh sim     the Verilator model -> target/hw/sim/life-sim
#                       (used by `geheimnis fpga --sim` and the gh-fpga tests)
#   hw/build.sh synth   yosys synthesis for the ULX3S (ECP5 85F) only: size check
#   hw/build.sh bit     synthesis, place and route, bitstream -> target/hw/ulx3s.bit
#   hw/build.sh flash   bit, then load it on the board with openFPGALoader
#
# Needs: verilator (sim); yosys, nextpnr-ecp5, ecppack, openFPGALoader (the
# rest), e.g. from the OSS CAD Suite: https://github.com/YosysHQ/oss-cad-suite-build
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
RTL="$ROOT/hw/rtl"
OUT="$ROOT/target/hw"
CORE="$RTL/life_engine.v $RTL/life_core.v"
BOARD="$RTL/uart.v $RTL/top_ulx3s.v"
mkdir -p "$OUT"

need() {
    command -v "$1" >/dev/null || { echo "hw/build.sh: $1 is not on the PATH" >&2; exit 1; }
}

sim() {
    need verilator
    mkdir -p "$OUT/sim"
    verilator --cc --exe --build -O3 -j 0 --x-assign fast --x-initial fast -CFLAGS -O2 \
        -Wno-fatal -Wno-WIDTHEXPAND -Wno-WIDTHTRUNC \
        --top-module life_core -Mdir "$OUT/sim-obj" -o "$OUT/sim/life-sim" \
        $CORE "$ROOT/hw/sim/harness.cpp" >"$OUT/sim.log" 2>&1 \
        || { cat "$OUT/sim.log" >&2; exit 1; }
    echo "built $OUT/sim/life-sim"
    # The board's serial port, which the harness above leaves out.
    verilator --binary --timing -Wno-fatal -Wno-WIDTHEXPAND -Wno-WIDTHTRUNC --top-module uart_tb \
        -Mdir "$OUT/uart-obj" -o "$OUT/sim/uart-tb" "$RTL/uart.v" "$ROOT/hw/sim/uart_tb.v" \
        >"$OUT/uart.log" 2>&1 || { cat "$OUT/uart.log" >&2; exit 1; }
    "$OUT/sim/uart-tb"
}

synth() {
    need yosys
    yosys -q -l "$OUT/yosys.log" -p "read_verilog $CORE $BOARD; synth_ecp5 -top top_ulx3s -json $OUT/ulx3s.json; stat" \
        || { tail -20 "$OUT/yosys.log" >&2; exit 1; }
    echo "synthesised $OUT/ulx3s.json; cells used:"
    sed -n '/=== top_ulx3s ===/,$p' "$OUT/yosys.log" | grep -E 'TRELLIS|DP16KD|LUT4|CCU2C|MULT|EHXPLLL' | awk '!seen[$0]++' | sed 's/^ */  /'
    echo "  (the ECP5 85F has 208 DP16KD block RAMs and 84k LUT4s)"
}

bit() {
    synth
    need nextpnr-ecp5
    need ecppack
    nextpnr-ecp5 --85k --package CABGA381 --json "$OUT/ulx3s.json" \
        --lpf "$ROOT/hw/ulx3s.lpf" --textcfg "$OUT/ulx3s.config" --freq 50 \
        --log "$OUT/nextpnr.log" -q \
        || { tail -30 "$OUT/nextpnr.log" >&2; exit 1; }
    ecppack --compress "$OUT/ulx3s.config" "$OUT/ulx3s.bit"
    grep "Max frequency" "$OUT/nextpnr.log" | tail -1
    echo "built $OUT/ulx3s.bit"
}

case "${1:-}" in
    sim) sim ;;
    synth) synth ;;
    bit) bit ;;
    flash)
        bit
        need openFPGALoader
        openFPGALoader -b ulx3s "$OUT/ulx3s.bit"
        ;;
    *) echo "usage: hw/build.sh sim|synth|bit|flash" >&2; exit 2 ;;
esac
