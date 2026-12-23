`timescale 1ns/1ps
module tb_core;
    reg clk=0, rst=1, cfg_valid=0, cfg_last=0, in_valid=0, out_ready=0;
    reg [255:0] cfg_word=0;
    reg signed [31:0] x=0,y=0,z=0;
    wire cfg_ready, in_ready, out_valid, hit, fault;
    geo_core dut(.*);
    always #5 clk=~clk;
    integer fd, fields, count, length, i, j, total=0, programs=0, stalls=0;
    reg [1:0] expected;
    initial begin
        repeat (110000) @(posedge clk);
        $fatal(1,"core timeout");
    end

    task automatic configure(input [255:0] word, input last);
        begin
            cfg_valid=1; cfg_last=last; cfg_word=word;
            @(posedge clk);
            if (!cfg_ready || in_ready) $fatal(1,"configuration handshake");
            @(negedge clk);
            cfg_valid=0;
            if (!last) begin
                @(posedge clk);
                if (in_ready) $fatal(1,"accepted incomplete program");
                @(negedge clk);
            end
        end
    endtask
    initial begin
        fd=$fopen("target/rtl/core.hex","r");
        if(!fd) $fatal(1,"missing core inputs");
        repeat(2) @(negedge clk);
        rst=0;
        @(negedge clk);
        if (in_ready || out_valid) $fatal(1,"program required");
        configure({8'h15,248'b0},1);
        in_valid=1;
        @(posedge clk);
        if(!in_ready) $fatal(1,"first point rejected");
        @(negedge clk);
        in_valid=0;
        repeat(2) @(negedge clk);
        rst=1;
        @(negedge clk);
        rst=0;
        repeat(6) begin
            @(negedge clk);
            if (in_ready || out_valid) $fatal(1,"reset failed");
        end
        fields=$fscanf(fd,"%d %d",length,count);
        while(fields==2) begin
            programs=programs+1;
            for (j=0; j<length; j=j+1) begin
                fields=$fscanf(fd,"%h",cfg_word);
                if(fields!=1) $fatal(1,"invalid config");
                configure(cfg_word,j==length-1);
            end
            for(i=0; i<count; i=i+1) begin
                fields=$fscanf(fd,"%h %h %h %h",x,y,z,expected);
                if(fields!=4) $fatal(1,"missing data");
                in_valid=1;
                @(posedge clk);
                if(!in_ready || out_valid) $fatal(1,"input handshake");
                @(negedge clk);
                in_valid=0; x=~x; y=~y; z=~z;
                while(!out_valid) begin
                    if(in_ready || cfg_ready) $fatal(1,"became ready while busy");
                    @(negedge clk);
                end
                repeat(total%4) begin
                    if({fault,hit}!==expected || cfg_ready || in_ready || !out_valid)
                        $fatal(1,"stalled output mismatch at %0d",total);
                    stalls=stalls+1;
                    @(negedge clk);
                end
                out_ready=1;
                @(posedge clk);
                if(!out_valid || {fault,hit}!==expected)
                    $fatal(1,"mismatch at %0d, got %b expected %b",total,{fault,hit},expected);
                total=total+1;
                @(negedge clk);
                out_ready=0;
            end
            fields=$fscanf(fd,"%d %d",length,count);
        end
        if(!$feof(fd) || total!=691 || programs!=11 || stalls==0) $fatal(1,"truncated test");
        repeat(5) begin @(negedge clk); if(out_valid) $fatal(1,"extra output"); end
        $display("PASS: %0d programs, %0d decisions, %0d stalled cycles, reset and reload",programs,total,stalls);
        $finish;
    end
endmodule
