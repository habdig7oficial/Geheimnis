// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Life computer in simulation: life_core.v compiled by Verilator, driven
// from stdin and answering on stdout with the same bytes the board's UART
// would carry. The host (crates/gh-fpga) cannot tell the two apart.
// On stderr at exit: the number of clocks simulated.

#include <cstdio>
#include <unistd.h>
#include "Vlife_core.h"
#include "verilated.h"

int main(int argc, char **argv) {
    Verilated::commandArgs(argc, argv);
    Vlife_core core;
    unsigned long long clocks = 0;
    auto tick = [&] {
        core.clk = 0;
        core.eval();
        core.clk = 1;
        core.eval();
        clocks++;
    };

    core.tx_ready = 1;
    core.rx_valid = 0;
    core.rst = 1;
    tick();
    tick();
    core.rst = 0;

    unsigned char out[4096];
    size_t pending = 0;
    auto flush = [&] {
        size_t done = 0;
        while (done < pending) {
            ssize_t n = write(1, out + done, pending - done);
            if (n <= 0) return false;
            done += size_t(n);
        }
        pending = 0;
        return true;
    };

    for (;;) {
        core.rx_valid = 0;
        if (core.rx_ready) {
            // Ready for a byte: everything answered so far goes out first,
            // since the host may be waiting for it before it sends more.
            unsigned char b;
            if (!flush()) break;
            if (read(0, &b, 1) != 1) break;
            core.rx_valid = 1;
            core.rx_data = b;
        }
        tick();
        if (core.tx_valid) {
            // tx_ready is always high: the byte is taken on this clock.
            out[pending++] = core.tx_data;
            if (pending == sizeof out && !flush()) break;
        }
    }
    flush();
    core.final();
    fprintf(stderr, "life_core: %llu clocks\n", clocks);
    return 0;
}
