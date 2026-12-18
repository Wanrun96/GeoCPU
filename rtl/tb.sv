`timescale 1ns/1ps
module tb;
    reg clk = 0, rst = 1, in_valid = 0, out_ready = 0;
    wire in_ready, out_valid, hit, fault;
    reg [7:0] opcode = 8'hff;
    reg signed [31:0] x, y, z, ax, ay, az, bx, by, bz;
    reg [31:0] radius_mm;
    geo_filter dut(.*);
    always #5 clk = ~clk;

    integer fd, fields, cycle = 0, sent = 0, received = 0, stalls = 0;
    reg [1:0] answer, held;
    reg [1:0] queue [0:4095];
    reg blocked = 0, done = 0;
    reg [31:0] rng = 32'h9371ae55;

    initial begin
        fd = $fopen("target/rtl/vectors.hex","r");
        if (!fd) $fatal(1,"cannot read Rust vectors");
        // Fill all stages, stall on the first result and flush with reset.
        repeat (2) @(negedge clk);
        rst = 0;
        in_valid = 1;
        repeat (3) @(negedge clk);
        if (!out_valid || in_ready) $fatal(1,"expected a full pipeline");
        rst = 1;
        in_valid = 0;
        @(negedge clk);
        rst = 0;
        while (!done || received != sent || cycle < 10) begin
            #1;
            if (cycle == 0 && out_valid) $fatal(1,"reset failed to flush");
            rng = rng ^ (rng << 13);
            rng = rng ^ (rng >> 17);
            rng = rng ^ (rng << 5);
            // Exercise a continuous stream, then random bubbles and stalls.
            out_ready = cycle < 32 || rng[0] || rng[1];
            if (!in_valid && !done && (cycle < 32 || rng[4] || rng[5])) begin
                fields = $fscanf(fd,"%h %h %h %h %h %h %h %h %h %h %h %h",
                    opcode,x,y,z,ax,ay,az,bx,by,bz,radius_mm,answer);
                if (fields == 12) in_valid = 1;
                else if (fields <= 0 && $feof(fd)) done = 1;
                else $fatal(1,"malformed vector after %0d rows",sent);
            end
            @(posedge clk);
            if (cycle < 32 && !in_ready) $fatal(1,"unexpected input stall");
            if (cycle >= 3 && cycle < 32 && !out_valid) $fatal(1,"throughput gap");
            if (blocked && (!out_valid || {fault,hit} !== held))
                $fatal(1,"result changed under backpressure");
            blocked = out_valid && !out_ready;
            held = {fault,hit};
            if (blocked) stalls = stalls+1;
            if (out_valid && out_ready) begin
                if (received >= sent || held !== queue[received % 4096])
                    $fatal(1,"mismatch at %0d: got %b expected %b",received,held,queue[received % 4096]);
                received = received+1;
            end
            if (in_valid && in_ready) begin
                queue[sent % 4096] = answer;
                sent = sent+1;
                #1 in_valid = 0;
            end
            cycle = cycle+1;
            if (cycle > 30000) $fatal(1,"timeout");
            @(negedge clk);
        end
        out_ready = 1;
        repeat (4) begin
            @(posedge clk);
            if (out_valid) $fatal(1,"extra output");
        end
        if (sent != 4107 || received != sent || stalls == 0) $fatal(1,"incomplete test");
        $display("PASS: %0d Rust vectors, %0d stalled cycles, reset, full rate and drain",received,stalls);
        $finish;
    end
endmodule
