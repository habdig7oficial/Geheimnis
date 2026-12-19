// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Life computer: the grid memory, the engine (life_engine.v), an entry
// list that feeds gliders in and watches for them, a machine that runs
// tick after tick with registers and an input queue, and the command
// decoder a host talks to one byte at a time (UART on the board,
// stdin/stdout in the Verilator harness). The host side is crates/gh-fpga.
//
// After every generation g the entry list is scanned, in order:
//   inject entries (kind 0): if g % 30 == phase and source bit `index` is
//     1, OR `mask` into the word at `addr` (an input's glider; see
//     gh_life::Injection);
//   probe entries (kind 1): while sampling, if the word at `addr` has a
//     live cell under `mask`, set sink bit `index`.
//
// A machine tick (see crates/gh-fpga/src/machine.rs, which this matches bit
// for bit): sources = registers | queue head << 48 | port << 56 | valid << 60;
// `settle` generations, then `window` sampled ones; then the registers take
// sinks[47:0], the queue is popped if sinks[61] (take), and the host gets
// the event 't' tick:u32 sinks:u64.
//
// Commands; each is answered when done. Numbers are little-endian.
//
//   'I'                       -> 'i' version:u8 mem_words:u32 max_wpr:u16 entries:u8 (in 64s)
//   'G' width:u16 height:u16  -> 'k', or 'e' if it does not fit   (generation := 0)
//   'Z'                       -> 'k'   clear the grid               (generation := 0)
//   'B' addr:u32 n:u16 n*u64  -> 'k'   write words
//   'J' n:u16 n*entry         -> 'k'   set the entry list; entry = addr:u32 kind:u8
//                                      phase:u8 index:u8 mask:u64 (15 bytes)
//   'V' sources:u64           -> 'k'   set the source bits (for 'R')
//   'C'                       -> 'k'   clear the sink bits
//   'R' gens:u32 sample:u8    -> 'k'   step `gens` generations
//   'Q'                       -> 'q' sinks:u64
//   'X' addr:u32              -> 'x' word:u64
//   'M' settle:u32 window:u8 registers:u64
//                             -> 'k'   start the machine (generation := 0); it
//                                      runs until 'S', sending 't' events
//   'T' port:u8 byte:u8       -> 'k', or 'f' if the queue is full
//   'S'                       -> 'k'   once the machine has stopped
//   anything else, or a grid command while the machine runs -> 'e'

module life_core #(
    parameter ADDR_W = 20,
    parameter MEM_WORDS = 1048576,
    parameter WPR_W = 8,
    parameter MAX_WPR = 128,
    parameter ENTRY_W = 11            // 2^ENTRY_W entries
) (
    input  wire       clk,
    input  wire       rst,
    input  wire       rx_valid,
    input  wire [7:0] rx_data,
    output wire       rx_ready,       // a byte offered while low is lost
    output reg        tx_valid,
    output reg  [7:0] tx_data,
    input  wire       tx_ready,
    output wire       active,         // anything running or being sent
    output wire       stepping,
    output reg [63:0] sinks
);
    localparam VERSION = 8'd2;
    localparam ENTRIES = 1 << ENTRY_W;

    // ---- grid memory: one read port, one write port, three masters ------
    reg [63:0] mem [0:MEM_WORDS-1];
    reg [63:0] mem_q;
    wire              e_re, e_we;
    wire [ADDR_W-1:0] e_raddr, e_waddr;
    wire [63:0]       e_wdata;
    reg               o_re, o_we;         // the other masters: scan, host
    reg  [ADDR_W-1:0] o_raddr, o_waddr;
    reg  [63:0]       o_wdata;
    wire              e_busy;
    wire              re    = e_busy ? e_re    : o_re;
    wire [ADDR_W-1:0] raddr = e_busy ? e_raddr : o_raddr;
    wire              we    = e_busy ? e_we    : o_we;
    wire [ADDR_W-1:0] waddr = e_busy ? e_waddr : o_waddr;
    wire [63:0]       wdata = e_busy ? e_wdata : o_wdata;
    always @(posedge clk) begin
        if (re) mem_q <= mem[raddr];
        if (we) mem[waddr] <= wdata;
    end

    // ---- grid shape ------------------------------------------------------
    reg [15:0]      width, height;
    reg [WPR_W-1:0] wpr;
    reg [31:0]      total;
    wire [63:0] tail_mask = width[5:0] == 0 ? ~64'd0 : ~(~64'd0 << width[5:0]);

    reg e_start;
    life_engine #(.ADDR_W(ADDR_W), .WPR_W(WPR_W), .MAX_WPR(MAX_WPR)) engine (
        .clk(clk), .rst(rst), .start(e_start), .gens(32'd1),
        .wpr(wpr), .height(height), .tail_mask(tail_mask), .busy(e_busy),
        .mem_re(e_re), .mem_raddr(e_raddr), .mem_rdata(mem_q),
        .mem_we(e_we), .mem_waddr(e_waddr), .mem_wdata(e_wdata),
        .out_valid(), .out_y(), .out_k()
    );

    // ---- entry list: meta = {kind, phase:5, index:6, addr:20}, mask ------
    reg [31:0] ent_meta [0:ENTRIES-1];
    reg [63:0] ent_mask [0:ENTRIES-1];
    reg [31:0] ent_meta_q;
    reg [63:0] ent_mask_q;
    reg [ENTRY_W:0]   n_entries;
    reg [ENTRY_W-1:0] ent_raddr;
    reg               ent_we;
    reg [ENTRY_W-1:0] ent_waddr;
    reg [31:0]        ent_wmeta;
    reg [63:0]        ent_wmask;
    always @(posedge clk) begin
        ent_meta_q <= ent_meta[ent_raddr];
        ent_mask_q <= ent_mask[ent_raddr];
        if (ent_we) begin
            ent_meta[ent_waddr] <= ent_wmeta;
            ent_mask[ent_waddr] <= ent_wmask;
        end
    end
    wire        q_kind  = ent_meta_q[31];
    wire [4:0]  q_phase = ent_meta_q[30:26];
    wire [5:0]  q_index = ent_meta_q[25:20];
    wire [19:0] q_addr  = ent_meta_q[19:0];

    // ---- input queue: 16 x {port, byte} ----------------------------------
    reg [11:0] fifo [0:15];
    reg [3:0]  f_rd, f_wr;
    reg [4:0]  f_count;
    wire [11:0] f_head = fifo[f_rd];

    // ---- state -----------------------------------------------------------
    reg [63:0] sources;
    reg [47:0] registers;
    reg [31:0] generation;
    reg [4:0]  phase;               // generation % 30

    // Generation sequencer: `sq_left` generations, each followed by a scan.
    localparam SQ_IDLE = 3'd0, SQ_GEN = 3'd1, SQ_WAIT = 3'd2, SQ_E0 = 3'd3,
               SQ_E1 = 3'd4, SQ_E1R = 3'd6, SQ_E2 = 3'd5;
    reg [2:0]  sq;
    reg [31:0] sq_left;
    reg        sq_sample;
    reg [1:0]  sq_delay;
    reg [ENTRY_W:0] sq_e;
    reg        sq_act;              // the current entry acts
    assign stepping = sq != SQ_IDLE;

    // Machine.
    localparam TK_IDLE = 3'd0, TK_START = 3'd1, TK_SETTLE = 3'd2, TK_SAMPLE = 3'd3,
               TK_END = 3'd4, TK_EVENT = 3'd5;
    reg [2:0]  tk;
    reg [31:0] tk_settle;
    reg [7:0]  tk_window;
    reg [31:0] tk_n;
    reg        tk_stop;

    // Sender: one message (up to 13 bytes) at a time, replies first.
    reg [103:0] rep_buf, ev_buf, tx_buf;
    reg [3:0]   rep_len, tx_len;
    reg         rep_req, ev_req;

    // Command decoder.
    localparam S_CMD = 4'd0, S_ARGS = 4'd1, S_EXEC = 4'd2, S_WORD = 4'd3,
               S_ENTRY = 4'd4, S_CLEAR = 4'd5, S_RUN = 4'd6, S_PEEK = 4'd7,
               S_REPLY = 4'd8, S_STOP = 4'd9;
    reg [3:0]   state;
    reg [7:0]   cmd;
    reg [3:0]   need, got;
    reg [119:0] arg;
    reg [31:0]  addr;
    reg [15:0]  left;
    reg [ENTRY_W:0] entry;
    reg [1:0]   wait_q;

    assign rx_ready = state == S_CMD || state == S_ARGS || state == S_WORD || state == S_ENTRY;
    assign active = state != S_CMD || tk != TK_IDLE || sq != SQ_IDLE || rep_req || ev_req
                    || tx_len != 0 || tx_valid;

    function [3:0] arg_bytes(input [7:0] c);
        case (c)
            "G": arg_bytes = 4;
            "B": arg_bytes = 6;
            "J": arg_bytes = 2;
            "V": arg_bytes = 8;
            "R": arg_bytes = 5;
            "X": arg_bytes = 4;
            "M": arg_bytes = 13;
            "T": arg_bytes = 2;
            default: arg_bytes = 0;
        endcase
    endfunction

    wire [16:0] wsum = arg[15:0] + 17'd63;
    wire [10:0] new_wpr = wsum[16:6];
    localparam [15:0] WPR16 = MAX_WPR;
    localparam [31:0] WORDS32 = MEM_WORDS;
    localparam [7:0]  ENT64 = ENTRIES / 64;
    wire running = tk != TK_IDLE;

    task reply(input [103:0] bytes, input [3:0] len);
        begin
            rep_buf <= bytes;
            rep_len <= len;
            rep_req <= 1'b1;
            state <= S_REPLY;
        end
    endtask

    always @(posedge clk) begin
        e_start <= 1'b0;
        o_re <= 1'b0;
        o_we <= 1'b0;
        ent_we <= 1'b0;

        if (rst) begin
            state <= S_CMD;
            sq <= SQ_IDLE;
            tk <= TK_IDLE;
            tx_valid <= 1'b0;
            tx_len <= 0;
            rep_req <= 1'b0;
            ev_req <= 1'b0;
            n_entries <= 0;
            sinks <= 0;
            sources <= 0;
            registers <= 0;
            f_rd <= 0;
            f_wr <= 0;
            f_count <= 0;
            width <= 16'd64;
            height <= 16'd1;
            wpr <= 1;
            total <= 1;
            generation <= 0;
            phase <= 0;
        end else begin
            // ---- sender --------------------------------------------------
            if (tx_valid) begin
                if (tx_ready) tx_valid <= 1'b0;
            end else if (tx_len != 0) begin
                tx_valid <= 1'b1;
                tx_data <= tx_buf[7:0];
                tx_buf <= tx_buf >> 8;
                tx_len <= tx_len - 1'b1;
            end else if (rep_req) begin
                tx_buf <= rep_buf;
                tx_len <= rep_len;
                rep_req <= 1'b0;
            end else if (ev_req) begin
                tx_buf <= ev_buf;
                tx_len <= 4'd13;
                ev_req <= 1'b0;
            end

            // ---- generation sequencer -------------------------------------
            case (sq)
                SQ_IDLE: ;
                SQ_GEN: begin
                    if (sq_left == 0) begin
                        sq <= SQ_IDLE;
                    end else begin
                        e_start <= 1'b1;
                        sq_delay <= 2'd2;
                        sq <= SQ_WAIT;
                    end
                end
                SQ_WAIT: begin
                    // busy rises the clock after start
                    if (sq_delay != 0) sq_delay <= sq_delay - 1'b1;
                    else if (!e_busy) begin
                        generation <= generation + 1'b1;
                        phase <= phase == 5'd29 ? 5'd0 : phase + 1'b1;
                        sq_e <= 0;
                        ent_raddr <= 0;
                        sq <= SQ_E0;
                    end
                end
                SQ_E0: begin
                    // ent_*_q holds entry sq_e from now on
                    if (sq_e == n_entries) begin
                        sq_left <= sq_left - 1'b1;
                        sq <= SQ_GEN;
                    end else begin
                        sq <= SQ_E1;
                    end
                end
                SQ_E1: begin
                    sq_act <= q_kind ? sq_sample : (q_phase == phase && sources[q_index]);
                    o_re <= 1'b1;
                    o_raddr <= q_addr[ADDR_W-1:0];
                    sq <= SQ_E1R;
                end
                SQ_E1R: sq <= SQ_E2;        // the memory reads on this clock
                SQ_E2: begin
                    // mem_q holds the word
                    if (sq_act) begin
                        if (q_kind) begin
                            if (|(mem_q & ent_mask_q)) sinks[q_index] <= 1'b1;
                        end else begin
                            o_we <= 1'b1;
                            o_waddr <= q_addr[ADDR_W-1:0];
                            o_wdata <= mem_q | ent_mask_q;
                        end
                    end
                    sq_e <= sq_e + 1'b1;
                    ent_raddr <= sq_e[ENTRY_W-1:0] + 1'b1;
                    sq <= SQ_E0;
                end
                default: sq <= SQ_IDLE;
            endcase

            // ---- machine ---------------------------------------------------
            case (tk)
                TK_IDLE: ;
                TK_START: begin
                    sources <= {3'd0, f_count != 0, f_head[11:8], f_head[7:0], registers};
                    sinks <= 0;
                    sq_left <= tk_settle;
                    sq_sample <= 1'b0;
                    sq <= SQ_GEN;
                    tk <= TK_SETTLE;
                end
                TK_SETTLE: if (sq == SQ_IDLE) begin
                    sq_left <= {24'd0, tk_window};
                    sq_sample <= 1'b1;
                    sq <= SQ_GEN;
                    tk <= TK_SAMPLE;
                end
                TK_SAMPLE: if (sq == SQ_IDLE) tk <= TK_END;
                TK_END: if (!ev_req) begin
                    registers <= sinks[47:0];
                    if (sinks[61] && f_count != 0) begin
                        f_rd <= f_rd + 1'b1;
                        f_count <= f_count - 1'b1;
                    end
                    ev_buf <= {sinks, tk_n, "t"};
                    ev_req <= 1'b1;
                    tk_n <= tk_n + 1'b1;
                    tk <= tk_stop ? TK_IDLE : TK_START;
                end
                default: tk <= TK_IDLE;
            endcase

            // ---- command decoder -----------------------------------------
            case (state)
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
                S_EXEC: if (running && cmd != "I" && cmd != "T" && cmd != "S" && cmd != "Q") begin
                    reply("e", 1);
                end else case (cmd)
                    "I": reply({ENT64, WPR16, WORDS32, VERSION, "i"}, 9);
                    "G": begin
                        if (arg[15:0] == 0 || arg[31:16] == 0 || new_wpr > MAX_WPR
                            || {5'd0, new_wpr} * {16'd0, arg[31:16]} > WORDS32) begin
                            reply("e", 1);
                        end else begin
                            width <= arg[15:0];
                            height <= arg[31:16];
                            wpr <= new_wpr[WPR_W-1:0];
                            total <= {5'd0, new_wpr} * {16'd0, arg[31:16]};
                            generation <= 0;
                            phase <= 0;
                            reply("k", 1);
                        end
                    end
                    "Z": begin
                        addr <= 0;
                        generation <= 0;
                        phase <= 0;
                        state <= S_CLEAR;
                    end
                    "B": begin
                        addr <= arg[31:0];
                        left <= arg[47:32];
                        got <= 0;
                        if (arg[47:32] == 0) reply("k", 1); else state <= S_WORD;
                    end
                    "J": begin
                        n_entries <= 0;
                        left <= arg[15:0];
                        entry <= 0;
                        got <= 0;
                        if (arg[15:0] > ENTRIES) reply("e", 1);
                        else if (arg[15:0] == 0) reply("k", 1);
                        else state <= S_ENTRY;
                    end
                    "V": begin
                        sources <= arg[63:0];
                        reply("k", 1);
                    end
                    "C": begin
                        sinks <= 0;
                        reply("k", 1);
                    end
                    "R": begin
                        sq_left <= arg[31:0];
                        sq_sample <= arg[39:32] != 0;
                        sq <= SQ_GEN;
                        wait_q <= 2'd1;
                        state <= S_RUN;
                    end
                    "Q": reply({sinks, "q"}, 9);
                    "X": begin
                        o_re <= 1'b1;
                        o_raddr <= arg[ADDR_W-1:0];
                        wait_q <= 2'd1;
                        state <= S_PEEK;
                    end
                    "M": begin
                        tk_settle <= arg[31:0];
                        tk_window <= arg[39:32];
                        registers <= arg[87:40];
                        tk_n <= 0;
                        tk_stop <= 1'b0;
                        generation <= 0;
                        phase <= 0;
                        tk <= TK_START;
                        reply("k", 1);
                    end
                    "T": begin
                        if (f_count == 16) begin
                            reply("f", 1);
                        end else begin
                            fifo[f_wr] <= {arg[3:0], arg[15:8]};
                            f_wr <= f_wr + 1'b1;
                            // a pop in this same clock (TK_END) is not lost
                            f_count <= f_count + 1'b1
                                       - ((tk == TK_END && !ev_req && sinks[61] && f_count != 0) ? 1'b1 : 1'b0);
                            reply("k", 1);
                        end
                    end
                    "S": begin
                        tk_stop <= 1'b1;
                        state <= S_STOP;
                    end
                    default: reply("e", 1);
                endcase
                S_WORD: if (rx_valid) begin
                    arg[got*8 +: 8] <= rx_data;
                    if (got == 7) begin
                        got <= 0;
                        if (addr < MEM_WORDS) begin
                            o_we <= 1'b1;
                            o_waddr <= addr[ADDR_W-1:0];
                            o_wdata <= {rx_data, arg[55:0]};
                        end
                        addr <= addr + 1'b1;
                        left <= left - 1'b1;
                        if (left == 1) reply("k", 1);
                    end else begin
                        got <= got + 1'b1;
                    end
                end
                S_ENTRY: if (rx_valid) begin
                    arg[got*8 +: 8] <= rx_data;
                    if (got == 14) begin
                        got <= 0;
                        ent_we <= 1'b1;
                        ent_waddr <= entry[ENTRY_W-1:0];
                        // addr:u32 kind:u8 phase:u8 index:u8 mask:u64
                        ent_wmeta <= {arg[32], arg[44:40], arg[53:48], arg[19:0]};
                        ent_wmask <= {rx_data, arg[111:56]};
                        entry <= entry + 1'b1;
                        n_entries <= entry + 1'b1;
                        left <= left - 1'b1;
                        if (left == 1) reply("k", 1);
                    end else begin
                        got <= got + 1'b1;
                    end
                end
                S_CLEAR: begin
                    o_we <= 1'b1;
                    o_waddr <= addr[ADDR_W-1:0];
                    o_wdata <= 64'd0;
                    addr <= addr + 1'b1;
                    if (addr + 1 >= total) reply("k", 1);
                end
                S_RUN: begin
                    if (wait_q != 0) wait_q <= wait_q - 1'b1;
                    else if (sq == SQ_IDLE) reply("k", 1);
                end
                S_PEEK: begin
                    if (wait_q != 0) wait_q <= wait_q - 1'b1;
                    else reply({40'd0, mem_q, "x"}, 9);
                end
                S_STOP: if (tk == TK_IDLE) reply("k", 1);
                S_REPLY: if (!rep_req) state <= S_CMD;
                default: state <= S_CMD;
            endcase
        end
    end
endmodule
