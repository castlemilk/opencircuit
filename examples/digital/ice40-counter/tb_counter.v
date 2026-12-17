`timescale 1ns/1ps
module tb_counter;
    reg clk = 1'b0;
    wire led;
    integer cycle;
    counter_led dut(.clk(clk), .led(led));
    always #5 clk = ~clk; // Accelerated logical clock; not a timing sign-off test.
    initial begin
        #1;
        if (led !== 1'b0)
            $fatal(1, "LED not low on power-up: %b", led);
        // Samples after nonblocking updates, at the falling edge.
        for (cycle = 1; cycle <= 4194304; cycle = cycle + 1) begin
            @(negedge clk);
            if (led !== ((cycle >= 2097152) && (cycle < 4194304)))
                $fatal(1, "wrong LED at cycle %0d: %b", cycle, led);
        end
        $display("PASS: first transition at 2097152 and wrap at 4194304 cycles");
        $finish;
    end
endmodule
