// Two-port reference design for the iCEstick reference board only.
module counter_led (
    input  wire clk,
    output wire led
);
    // FPGA power-up initialization is part of this specific target contract.
    reg [21:0] count = 22'd0;
    always @(posedge clk)
        count <= count + 22'd1;
    assign led = count[21];
endmodule
