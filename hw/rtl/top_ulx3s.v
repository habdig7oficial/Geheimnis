// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later
//
// The Life computer on a Radiona ULX3S (Lattice ECP5 85F): the 25 MHz clock
// multiplied to 50 MHz, the host link on the USB serial port at 2 Mbaud.
// LEDs: 0 = stepping, 1..7 = the first seven sink bits (a machine's
// registers, or a circuit's outputs).
// Button 0 (PWR) resets.

module top_ulx3s (
    input  wire       clk_25mhz,
    input  wire       ftdi_txd,     // from the host
    output wire       ftdi_rxd,     // to the host
    input  wire [6:0] btn,
    output wire [7:0] led,
    output wire       wifi_gpio0    // high: keeps the ESP32 from resetting the FPGA
);
    assign wifi_gpio0 = 1'b1;

    // 25 MHz -> 50 MHz (VCO 600 MHz), parameters as `ecppll -i 25 -o 50` gives.
    wire clk, locked;
    (* ICP_CURRENT="12" *) (* LPF_RESISTOR="8" *) (* MFG_ENABLE_FILTEROPAMP="1" *) (* MFG_GMCREF_SEL="2" *)
    EHXPLLL #(
        .PLLRST_ENA("DISABLED"), .INTFB_WAKE("DISABLED"), .STDBY_ENABLE("DISABLED"),
        .DPHASE_SOURCE("DISABLED"), .OUTDIVIDER_MUXA("DIVA"), .OUTDIVIDER_MUXB("DIVB"),
        .OUTDIVIDER_MUXC("DIVC"), .OUTDIVIDER_MUXD("DIVD"),
        .CLKI_DIV(1), .CLKOP_ENABLE("ENABLED"), .CLKOP_DIV(12), .CLKOP_CPHASE(5),
        .CLKOP_FPHASE(0), .FEEDBK_PATH("CLKOP"), .CLKFB_DIV(2)
    ) pll (
        .RST(1'b0), .STDBY(1'b0), .CLKI(clk_25mhz), .CLKOP(clk), .CLKFB(clk),
        .CLKINTFB(), .PHASESEL0(1'b0), .PHASESEL1(1'b0), .PHASEDIR(1'b1),
        .PHASESTEP(1'b1), .PHASELOADREG(1'b1), .PLLWAKESYNC(1'b0), .ENCLKOP(1'b0),
        .LOCK(locked)
    );

    // Reset until the PLL locks and while button 0 (active low) is pressed.
    reg [3:0] rst_q = 4'hF;
    always @(posedge clk) rst_q <= {rst_q[2:0], !locked || !btn[0]};
    wire rst = rst_q[3];

    wire       rx_valid, tx_valid, tx_ready, stepping;
    wire [7:0] rx_data, tx_data;
    wire [63:0] sinks;
    uart_rx #(.DIV(25)) urx (.clk(clk), .rst(rst), .rxd(ftdi_txd), .valid(rx_valid), .data(rx_data));
    uart_tx #(.DIV(25)) utx (.clk(clk), .rst(rst), .valid(tx_valid), .data(tx_data), .ready(tx_ready), .txd(ftdi_rxd));

    // 49152 words = 3 Mbit of the ECP5's 3.7 Mbit block RAM: e.g. an
    // 8192 x 384 or 4096 x 768 cell grid (examples/lisp/echo.lisp fits).
    // 1024 entries.
    life_core #(.ADDR_W(16), .MEM_WORDS(49152), .WPR_W(8), .MAX_WPR(128), .ENTRY_W(10)) core (
        .clk(clk), .rst(rst),
        .rx_valid(rx_valid), .rx_data(rx_data), .rx_ready(),
        .tx_valid(tx_valid), .tx_data(tx_data), .tx_ready(tx_ready),
        .active(), .stepping(stepping), .sinks(sinks)
    );

    assign led = {sinks[6:0], stepping};
endmodule
