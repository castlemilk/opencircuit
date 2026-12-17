`timescale 1ns/1ps
module tb_four_state;
    reg ena = 1'b0;
    reg enb = 1'b0;
    reg da = 1'b0;
    reg db = 1'b1;
    reg clk = 1'b0;
    reg q1, q2;
    tri bus_pin;
    assign bus_pin = ena ? da : 1'bz;
    assign bus_pin = enb ? db : 1'bz;
    always @(posedge clk) begin
        q1 <= da;
        q2 <= q1;
    end

    task check_bus;
        input expected;
        begin
            #1;
            if (bus_pin !== expected)
                $fatal(1, "bus %b vs expected %b", bus_pin, expected);
        end
    endtask

    initial begin
        $dumpfile("logic.vcd");
        $dumpvars(0, tb_four_state);
        check_bus(1'bz);             // No driver.
        if (q2 !== 1'bx) $fatal(1, "uninitialized register was not X");
        ena = 1'b1;
        check_bus(1'b0);             // One driver.
        enb = 1'b1;
        check_bus(1'bx);             // Opposing drivers.
        db = 1'b0;
        check_bus(1'b0);             // Equal drivers.
        ena = 1'b0;
        db = 1'b1;
        check_bus(1'b1);             // Release one driver.
        clk = 1'b1;
        #1;
        if (q1 !== 1'b0 || q2 !== 1'bx) $fatal(1, "same-edge sampling must use old q1");
        clk = 1'b0;
        da = 1'b1;
        #1;
        clk = 1'b1;
        #1;
        if (q1 !== 1'b1 || q2 !== 1'b0) $fatal(1, "registers did not advance together");
        $display("PASS: Z/0/X/0/1 driver resolution and nonblocking semantics");
        $finish;
    end
endmodule
