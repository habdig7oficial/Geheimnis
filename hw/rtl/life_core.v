// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Life computer: the grid memory, the engine, the output probes, and the
// command decoder a host talks to, one byte at a time (UART on the board,
// stdin/stdout in the Verilator harness). The host side is crates/gh-fpga.
//
// Every command is answered when it is done. Numbers are little-endian.
//
//   'I'                       -> 'i' version:u8 mem_words:u32 max_wpr:u16 max_entries:u8
//   'G' width:u16 height:u16  -> 'k', or 'e' if it does not fit
//   'Z'                       -> 'k'   clear the grid
//   'B' addr:u32 n:u16 n*u64  -> 'k'   write words
//   'P' n:u8 n*entry          -> 'k'   set the probes (n <= max_entries); entry =
//                                      row0:u16 row1:u16 word:u16 output:u8 mask:u64
//   'C'                       -> 'k'   clear the probe bits
//   'R' gens:u32 sample:u8    -> 'k'   step; if sample, a probe's output bit is set
//                                      when a word written in its rows and word
//                                      has a live cell under its mask
//   'Q'                       -> 'q' bits:u64
//   'X' addr:u32              -> 'x' word:u64
//   anything else             -> 'e'

module life_core #(
    parameter ADDR_W = 16,
    parameter MEM_WORDS = 65536,
    parameter WPR_W = 7,
    parameter MAX_WPR = 64,
    parameter MAX_ENTRIES = 64
) (
    input  wire       clk,
    input  wire       rst,
    input  wire       rx_valid,
    input  wire [7:0] rx_data,
    output wire       rx_ready,   // a byte offered while low is lost
    output reg        tx_valid,
    output reg  [7:0] tx_data,
    input  wire       tx_ready,
    output wire       busy,       // stepping
    output reg [63:0] probe_bits
);
    localparam VERSION = 8'd1;

    // ---- grid memory: one read port, one write port ---------------------
    reg [63:0] mem [0:MEM_WORDS-1];
    reg [63:0] mem_q;
    wire              e_re, e_we;
    wire [ADDR_W-1:0] e_raddr, e_waddr;
    wire [63:0]       e_wdata;
    reg               h_re, h_we;
    reg  [ADDR_W-1:0] h_raddr, h_waddr;
    reg  [63:0]       h_wdata;
    wire              re    = busy ? e_re    : h_re;
    wire [ADDR_W-1:0] raddr = busy ? e_raddr : h_raddr;
    wire              we    = busy ? e_we    : h_we;
    wire [ADDR_W-1:0] waddr = busy ? e_waddr : h_waddr;
    wire [63:0]       wdata = busy ? e_wdata : h_wdata;
    always @(posedge clk) begin
        if (re) mem_q <= mem[raddr];
        if (we) mem[waddr] <= wdata;
    end

    // ---- grid shape ------------------------------------------------------
    reg [15:0]      width, height;
    reg [WPR_W-1:0] wpr;
    reg [31:0]      total;        // wpr * height
    wire [63:0] tail_mask = width[5:0] == 0 ? ~64'd0 : ~(~64'd0 << width[5:0]);

    // ---- engine ----------------------------------------------------------
    reg         e_start;
    reg  [31:0] e_gens;
    reg         sampling;
    wire        o_valid;
    wire [15:0] o_y;
    wire [WPR_W-1:0] o_k;
    life_engine #(.ADDR_W(ADDR_W), .WPR_W(WPR_W), .MAX_WPR(MAX_WPR)) engine (
        .clk(clk), .rst(rst), .start(e_start), .gens(e_gens),
        .wpr(wpr), .height(height), .tail_mask(tail_mask), .busy(busy),
        .mem_re(e_re), .mem_raddr(e_raddr), .mem_rdata(mem_q),
        .mem_we(e_we), .mem_waddr(e_waddr), .mem_wdata(e_wdata),
        .out_valid(o_valid), .out_y(o_y), .out_k(o_k)
    );

    // ---- probes ----------------------------------------------------------
    reg [15:0] pr_row0 [0:MAX_ENTRIES-1];
    reg [15:0] pr_row1 [0:MAX_ENTRIES-1];
    reg [15:0] pr_word [0:MAX_ENTRIES-1];
    reg [5:0]  pr_out  [0:MAX_ENTRIES-1];
    reg [63:0] pr_mask [0:MAX_ENTRIES-1];
    reg [MAX_ENTRIES-1:0] pr_on;
    reg [63:0] hits;
    integer e;
    always @* begin
        hits = 64'd0;
        for (e = 0; e < MAX_ENTRIES; e = e + 1)
            if (o_valid && pr_on[e] && o_y >= pr_row0[e] && o_y <= pr_row1[e]
                && {{(16-WPR_W){1'b0}}, o_k} == pr_word[e] && |(e_wdata & pr_mask[e]))
                hits[pr_out[e]] = 1'b1;
    end

    // ---- command decoder -------------------------------------------------
    localparam S_CMD = 4'd0, S_ARGS = 4'd1, S_EXEC = 4'd2, S_WORD = 4'd3,
               S_ENTRY = 4'd4, S_CLEAR = 4'd5, S_RUN = 4'd6, S_PEEK = 4'd7,
               S_SEND = 4'd8;
    reg [3:0]   state;
    reg [7:0]   cmd;
    reg [3:0]   need, got;        // argument bytes
    reg [119:0] arg;              // the longest record: a probe entry, 15 bytes
    reg [31:0]  addr;
    reg [15:0]  left;             // words or entries still to come
    reg [6:0]   entry;
    reg [71:0]  out;              // reply bytes, first byte lowest
    reg [3:0]   out_len;
    reg [1:0]   wait_q;

    assign rx_ready = state == S_CMD || state == S_ARGS || state == S_WORD || state == S_ENTRY;

    function [3:0] arg_bytes(input [7:0] c);
        case (c)
            "G": arg_bytes = 4;
            "B": arg_bytes = 6;
            "P": arg_bytes = 1;
            "R": arg_bytes = 5;
            "X": arg_bytes = 4;
            default: arg_bytes = 0;
        endcase
    endfunction

    task reply1(input [7:0] b);
        begin
            out <= {64'd0, b};
            out_len <= 1;
            state <= S_SEND;
        end
    endtask

    wire [16:0] wsum = arg[15:0] + 17'd63;
    wire [10:0] new_wpr = wsum[16:6];     // words per row for 'G'
    localparam [7:0]  ENTRIES8 = MAX_ENTRIES;
    localparam [15:0] WPR16 = MAX_WPR;
    localparam [31:0] WORDS32 = MEM_WORDS;

    always @(posedge clk) begin
        e_start <= 1'b0;
        h_re <= 1'b0;
        h_we <= 1'b0;
        if (busy && sampling) probe_bits <= probe_bits | hits;
        if (rst) begin
            state <= S_CMD;
            tx_valid <= 1'b0;
            pr_on <= 0;
            probe_bits <= 0;
            width <= 16'd64;
            height <= 16'd1;
            wpr <= 1;
            total <= 1;
            sampling <= 1'b0;
        end else case (state)
            S_CMD: if (rx_valid) begin
                cmd <= rx_data;
                need <= arg_bytes(rx_data);
                got <= 0;
                arg <= 0;
                state <= arg_bytes(rx_data) == 0 ? S_EXEC : S_ARGS;
            end
            S_ARGS: if (rx_valid) begin
                arg[got*8 +: 8] <= rx_data;
                got <= got + 1'b1;
                if (got + 1'b1 == need) state <= S_EXEC;
            end
            S_EXEC: case (cmd)
                "I": begin
                    out <= {ENTRIES8, WPR16, WORDS32, VERSION, "i"};
                    out_len <= 9;
                    state <= S_SEND;
                end
                "G": begin
                    if (arg[15:0] == 0 || arg[31:16] == 0 || new_wpr > MAX_WPR
                        || {5'd0, new_wpr} * {16'd0, arg[31:16]} > WORDS32) begin
                        reply1("e");
                    end else begin
                        width <= arg[15:0];
                        height <= arg[31:16];
                        wpr <= new_wpr[WPR_W-1:0];
                        total <= {5'd0, new_wpr} * {16'd0, arg[31:16]};
                        reply1("k");
                    end
                end
                "Z": begin
                    addr <= 0;
                    state <= S_CLEAR;
                end
                "B": begin
                    addr <= arg[31:0];
                    left <= arg[47:32];
                    got <= 0;
                    if (arg[47:32] == 0) reply1("k"); else state <= S_WORD;
                end
                "P": begin
                    pr_on <= 0;
                    left <= {8'd0, arg[7:0]};
                    entry <= 0;
                    got <= 0;
                    if (arg[7:0] > MAX_ENTRIES) reply1("e");
                    else if (arg[7:0] == 0) reply1("k");
                    else state <= S_ENTRY;
                end
                "C": begin
                    probe_bits <= 0;
                    reply1("k");
                end
                "R": begin
                    e_gens <= arg[31:0];
                    sampling <= arg[39:32] != 0;
                    e_start <= 1'b1;
                    wait_q <= 2'd2;
                    state <= S_RUN;
                end
                "Q": begin
                    out <= {probe_bits, "q"};
                    out_len <= 9;
                    state <= S_SEND;
                end
                "X": begin
                    h_re <= 1'b1;
                    h_raddr <= arg[ADDR_W-1:0];
                    wait_q <= 2'd1;
                    state <= S_PEEK;
                end
                default: reply1("e");
            endcase
            S_WORD: if (rx_valid) begin
                arg[got*8 +: 8] <= rx_data;
                if (got == 7) begin
                    got <= 0;
                    if (addr < MEM_WORDS) begin
                        h_we <= 1'b1;
                        h_waddr <= addr[ADDR_W-1:0];
                        h_wdata <= {rx_data, arg[55:0]};
                    end
                    addr <= addr + 1'b1;
                    left <= left - 1'b1;
                    if (left == 1) reply1("k");
                end else begin
                    got <= got + 1'b1;
                end
            end
            S_ENTRY: if (rx_valid) begin
                arg[got*8 +: 8] <= rx_data;
                if (got == 14) begin
                    got <= 0;
                    pr_row0[entry[5:0]] <= arg[15:0];
                    pr_row1[entry[5:0]] <= arg[31:16];
                    pr_word[entry[5:0]] <= arg[47:32];
                    pr_out[entry[5:0]]  <= arg[53:48];
                    pr_mask[entry[5:0]] <= {rx_data, arg[111:56]};
                    pr_on[entry[5:0]] <= 1'b1;
                    entry <= entry + 1'b1;
                    left <= left - 1'b1;
                    if (left == 1) reply1("k");
                end else begin
                    got <= got + 1'b1;
                end
            end
            S_CLEAR: begin
                h_we <= 1'b1;
                h_waddr <= addr[ADDR_W-1:0];
                h_wdata <= 64'd0;
                addr <= addr + 1'b1;
                if (addr + 1 >= total) reply1("k");
            end
            S_RUN: begin
                // The engine raises busy the clock after start.
                if (wait_q != 0) wait_q <= wait_q - 1'b1;
                else if (!busy) begin
                    sampling <= 1'b0;
                    reply1("k");
                end
            end
            S_PEEK: begin
                if (wait_q != 0) wait_q <= wait_q - 1'b1;
                else begin
                    out <= {mem_q, "x"};
                    out_len <= 9;
                    state <= S_SEND;
                end
            end
            S_SEND: begin
                if (tx_valid && tx_ready) begin
                    tx_valid <= 1'b0;
                    if (out_len == 0) state <= S_CMD;
                end else if (!tx_valid) begin
                    if (out_len == 0) begin
                        state <= S_CMD;
                    end else begin
                        tx_valid <= 1'b1;
                        tx_data <= out[7:0];
                        out <= out >> 8;
                        out_len <= out_len - 1'b1;
                    end
                end
            end
            default: state <= S_CMD;
        endcase
    end
endmodule
