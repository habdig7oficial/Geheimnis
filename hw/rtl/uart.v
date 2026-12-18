// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// 8N1 serial port, `DIV` clocks a bit (50 MHz / 25 = 2 Mbaud).

module uart_rx #(parameter DIV = 25) (
    input  wire       clk,
    input  wire       rst,
    input  wire       rxd,
    output reg        valid,    // one clock per byte
    output reg  [7:0] data
);
    reg [2:0]  sync;            // metastability guard, then the line
    reg [15:0] count;
    reg [3:0]  bit_n;           // 0: start bit, 1..8: data, 9: stop bit
    reg        active;
    wire line = sync[2];
    always @(posedge clk) begin
        sync <= {sync[1:0], rxd};
        valid <= 1'b0;
        if (rst) begin
            active <= 1'b0;
            sync <= 3'b111;
        end else if (!active) begin
            if (!line) begin                     // start bit: sample mid-bit
                active <= 1'b1;
                count <= DIV / 2;
                bit_n <= 0;
            end
        end else if (count != 0) begin
            count <= count - 1'b1;
        end else begin
            count <= DIV - 1;
            bit_n <= bit_n + 1'b1;
            if (bit_n == 0) begin
                if (line) active <= 1'b0;        // a glitch, not a start bit
            end else if (bit_n <= 8) begin
                data <= {line, data[7:1]};
            end else begin
                active <= 1'b0;
                valid <= line;                   // a byte only with its stop bit
            end
        end
    end
endmodule

module uart_tx #(parameter DIV = 25) (
    input  wire       clk,
    input  wire       rst,
    input  wire       valid,
    input  wire [7:0] data,
    output wire       ready,
    output wire       txd
);
    reg [9:0]  shift;           // stop, data, start; shifted out LSB first
    reg [3:0]  left;
    reg [15:0] count;
    assign ready = left == 0;
    assign txd = left == 0 ? 1'b1 : shift[0];
    always @(posedge clk) begin
        if (rst) begin
            left <= 0;
        end else if (left == 0) begin
            if (valid) begin
                shift <= {1'b1, data, 1'b0};
                left <= 10;
                count <= DIV - 1;
            end
        end else if (count != 0) begin
            count <= count - 1'b1;
        end else begin
            count <= DIV - 1;
            shift <= {1'b1, shift[9:1]};
            left <= left - 1'b1;
        end
    end
endmodule
