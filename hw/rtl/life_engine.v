// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Game of Life in hardware: steps a grid held in block RAM, 64 cells per
// clock. It computes exactly what Grid::step in crates/gh-life/src/grid.rs
// computes (the golden model): `height` rows of `wpr` 64-bit words, bit i of
// word k being cell x = 64k + i, dead cells all around, and the bits past
// `width` in a row's last word kept dead by `tail_mask`.
//
// Streaming, in place. Each generation reads the rows in order. Rows r-1 and
// r-2 (their *old* values) wait in two line buffers, so when word k of row r
// arrives the column (row r-2, r-1, r) of word k is complete. Three columns
// side by side (k-2, k-1, k) give word k-1 of row r-1 its 3x3 neighbourhood,
// and its next value is written back over it: row r-1 is never read from the
// grid again in this generation. Every row gets one extra zero column (its
// right border) and the sweep one extra zero row (the bottom border), so a
// generation takes (height + 1) * (wpr + 1) clocks plus a few to drain.

module life_engine #(
    parameter ADDR_W = 16,
    parameter WPR_W = 7,          // wpr <= 2^WPR_W - 1
    parameter MAX_WPR = 64
) (
    input  wire              clk,
    input  wire              rst,
    input  wire              start,     // pulse: run `gens` generations
    input  wire [31:0]       gens,
    input  wire [WPR_W-1:0]  wpr,
    input  wire [15:0]       height,
    input  wire [63:0]       tail_mask,
    output reg               busy,

    output wire              mem_re,
    output wire [ADDR_W-1:0] mem_raddr,
    input  wire [63:0]       mem_rdata, // one clock after mem_re
    output reg               mem_we,
    output reg  [ADDR_W-1:0] mem_waddr,
    output reg  [63:0]       mem_wdata,

    // Every word written, with its place: for the probes.
    output wire              out_valid,
    output reg  [15:0]       out_y,
    output reg  [WPR_W-1:0]  out_k
);
    assign out_valid = mem_we;

    // ---- stage 0: walk (r, k) over (height + 1) x (wpr + 1) -------------
    reg [31:0]       gens_left;
    reg              issuing;
    reg [15:0]       r0;
    reg [WPR_W-1:0]  k0;
    reg [ADDR_W-1:0] raddr;
    reg [2:0]        drain;

    wire in_row  = r0 < height;
    wire in_word = k0 < wpr;
    assign mem_re    = issuing && in_row && in_word;
    assign mem_raddr = raddr;

    // Line buffers: lb1[k] holds row r-1, lb0[k] row r-2 (old values).
    reg [63:0] lb0 [0:MAX_WPR-1];
    reg [63:0] lb1 [0:MAX_WPR-1];
    reg [63:0] lb0_q, lb1_q;
    localparam LB_W = $clog2(MAX_WPR);    // k < wpr <= MAX_WPR here

    // ---- stage 1: the column (p, c, n) of word k1 ------------------------
    reg              v1;
    reg [15:0]       r1;
    reg [WPR_W-1:0]  k1;
    wire word1 = k1 < wpr;
    wire [63:0] n1 = (word1 && r1 < height) ? mem_rdata : 64'd0;
    wire [63:0] c1 = (word1 && r1 >= 1) ? lb1_q : 64'd0;
    wire [63:0] p1 = (word1 && r1 >= 2) ? lb0_q : 64'd0;

    // ---- stage 2: three columns -> the next value of word k2-1 -----------
    reg              v2;
    reg [15:0]       r2;
    reg [WPR_W-1:0]  k2;
    reg [63:0] p2, c2, n2;           // column k2 (right)
    reg [63:0] pm, cm, nm;           // column k2-1 (middle: the word computed)
    reg [63:0] pl, cl, nl;           // column k2-2 (left)

    // Each row extended by one neighbour bit on both sides: e[i+1] = cell i.
    wire [65:0] pe = {p2[0], pm, pl[63]};
    wire [65:0] ce = {c2[0], cm, cl[63]};
    wire [65:0] ne = {n2[0], nm, nl[63]};
    reg  [63:0] next;
    integer i;
    reg [3:0] cnt;
    always @* begin
        for (i = 0; i < 64; i = i + 1) begin
            cnt = {3'd0, pe[i]} + pe[i+1] + pe[i+2]
                + ce[i] + ce[i+2]
                + ne[i] + ne[i+1] + ne[i+2];
            next[i] = (cnt == 4'd3) || (ce[i+1] && cnt == 4'd2);
        end
    end
    wire last_word = (k2 - 1'b1) == (wpr - 1'b1);
    wire emit = v2 && k2 != 0 && r2 != 0;

    always @(posedge clk) begin
        if (rst) begin
            busy <= 1'b0;
            issuing <= 1'b0;
            v1 <= 1'b0;
            v2 <= 1'b0;
            mem_we <= 1'b0;
        end else begin
            // stage 0
            if (start && !busy) begin
                busy <= gens != 0;
                issuing <= gens != 0;
                gens_left <= gens;
                r0 <= 0;
                k0 <= 0;
                raddr <= 0;
                mem_waddr <= 0;
            end else if (issuing) begin
                if (mem_re) raddr <= raddr + 1'b1;
                if (k0 == wpr) begin
                    k0 <= 0;
                    if (r0 == height) begin
                        issuing <= 1'b0;
                        drain <= 3'd4;
                    end
                    r0 <= r0 + 1'b1;
                end else begin
                    k0 <= k0 + 1'b1;
                end
            end else if (busy) begin
                if (drain != 0) begin
                    drain <= drain - 1'b1;
                end else if (gens_left == 1) begin
                    busy <= 1'b0;
                end else begin
                    gens_left <= gens_left - 1'b1;
                    issuing <= 1'b1;
                    r0 <= 0;
                    k0 <= 0;
                    raddr <= 0;
                    mem_waddr <= 0;
                end
            end
            v1 <= issuing;
            r1 <= r0;
            k1 <= k0;
            if (issuing && in_word) begin
                lb0_q <= lb0[k0[LB_W-1:0]];
                lb1_q <= lb1[k0[LB_W-1:0]];
            end

            // stage 1
            if (v1 && word1) begin
                lb1[k1[LB_W-1:0]] <= n1;
                lb0[k1[LB_W-1:0]] <= c1;
            end
            v2 <= v1;
            r2 <= r1;
            k2 <= k1;
            p2 <= p1;
            c2 <= c1;
            n2 <= n1;

            // stage 2
            if (v2) begin
                if (k2 == 0) begin
                    {pl, cl, nl} <= 192'd0;
                end else begin
                    {pl, cl, nl} <= {pm, cm, nm};
                end
                {pm, cm, nm} <= {p2, c2, n2};
            end
            if (mem_we) mem_waddr <= mem_waddr + 1'b1;
            mem_we <= emit;
            mem_wdata <= last_word ? (next & tail_mask) : next;
            out_y <= r2 - 1'b1;
            out_k <= k2 - 1'b1;
        end
    end
endmodule
