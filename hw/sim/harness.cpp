// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Life computer in simulation: life_core.v compiled by Verilator, driven
// from stdin and answering on stdout with the same bytes the board's UART
// would carry. The host (crates/gh-fpga) cannot tell the two apart.
//
// It runs in real time: while the core is busy (a running machine never
// stops being busy) stdin is polled without blocking, so bytes typed at any
// moment reach the machine and its events come out as they happen. Only an
// idle core waits for the host. On stderr at exit: the clocks simulated.

#include <cstdio>
#include <poll.h>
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

    unsigned char in[4096], out[4096];
    size_t in_at = 0, in_len = 0, pending = 0;
    bool eof = false;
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
    // Reads what stdin has; blocks only if `wait`.
    auto fill = [&](bool wait) {
        if (in_at < in_len || eof) return;
        pollfd p = {0, POLLIN, 0};
        if (!wait && poll(&p, 1, 0) <= 0) return;
        ssize_t n = read(0, in, sizeof in);
        if (n <= 0) eof = true;
        in_at = 0;
        in_len = n > 0 ? size_t(n) : 0;
    };

    for (;;) {
        core.rx_valid = 0;
        if (core.rx_ready) {
            bool idle = !core.active;
            if ((clocks & 4095) == 0 || idle) {
                if (!flush()) break;
                fill(idle);
            }
            if (in_at < in_len) {
                core.rx_valid = 1;
                core.rx_data = in[in_at++];
            } else if (eof) {
                break;
            }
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
