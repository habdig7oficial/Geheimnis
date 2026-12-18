// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// uart_tx -> uart_rx loopback: every byte value arrives intact, back to back,
// and a glitch on the idle line is not taken for a byte.

`timescale 1ns / 1ps
module uart_tb;
    reg clk = 0, rst = 1, valid = 0, glitch = 0;
    reg [7:0] data;
    wire ready, line, got;
    wire [7:0] got_data;
    always #10 clk = !clk;          // 50 MHz
    uart_tx #(.DIV(25)) tx (.clk(clk), .rst(rst), .valid(valid), .data(data), .ready(ready), .txd(line));
    uart_rx #(.DIV(25)) rx (.clk(clk), .rst(rst), .rxd(line & !glitch), .valid(got), .data(got_data));

    integer sent = 0, received = 0, errors = 0;
    always @(posedge clk) if (got) begin
        if (got_data !== received[7:0]) begin
            $display("byte %0d arrived as %0d", received, got_data);
            errors = errors + 1;
        end
        received = received + 1;
    end

    initial begin
        repeat (4) @(posedge clk);
        rst = 0;
        repeat (100) @(posedge clk);
        glitch = 1;                 // 3 clocks low: shorter than half a bit
        repeat (3) @(posedge clk);
        glitch = 0;
        repeat (100) @(posedge clk);
        while (sent < 256) begin
            @(posedge clk);
            if (ready && !valid) begin
                data <= sent[7:0];
                valid <= 1;
                sent = sent + 1;
            end else begin
                valid <= 0;
            end
        end
        @(posedge clk) valid <= 0;
        repeat (400) @(posedge clk);
        if (received != 256 || errors != 0) begin
            $display("uart: FAILED, %0d of 256 bytes, %0d wrong", received, errors);
            $fatal(1);
        end
        $display("uart: 256 bytes looped back ok");
        $finish;
    end
endmodule
