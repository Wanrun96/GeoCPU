`timescale 1ns/1ps
// Programmable tile predicate engine. Load one to sixteen words while idle,
// assert cfg_last on the final word, then send any number of XYZ records.
module geo_core(
    input wire clk, rst,
    input wire cfg_valid, cfg_last,
    output wire cfg_ready,
    input wire [255:0] cfg_word,
    input wire in_valid,
    output wire in_ready,
    input wire signed [31:0] x,y,z,
    output wire out_valid,
    input wire out_ready,
    output reg hit, fault
);
    localparam [7:0] BOX=8'h10, BALL=8'h15, F_AND=8'h1d, F_OR=8'h1e,
                     F_XOR=8'h1f, F_NOT=8'h20;
    localparam [1:0] IDLE=0, RUN=1, WAIT_RESULT=2, RETURN_DATA=3;
    reg [1:0] state;
    reg [255:0] code [0:15];
    reg [4:0] loading;
    reg [3:0] pc, last_pc;
    reg loaded, overflow;
    reg [15:0] flags, initialized;
    reg signed [31:0] px, py, pz;
    wire [255:0] word = code[pc];
    wire [7:0] op = word[255:248];
    wire [3:0] dst = word[243:240];
    wire [3:0] a = word[235:232];
    wire [3:0] b = word[227:224];
    wire spatial = op==BOX || op==BALL;
    wire binary_op = op==F_AND || op==F_OR || op==F_XOR;
    wire bad_register = |word[247:244] || |word[239:236] || |word[231:228];
    wire bad_op = overflow || bad_register ||
        (spatial ? (a!=0 || b!=0) :
         ((!binary_op && op!=F_NOT) || !initialized[a] ||
          (binary_op && !initialized[b]) || (op==F_NOT && b!=0)));
    wire logic_hit = op==F_AND ? flags[a] & flags[b] :
                     op==F_OR  ? flags[a] | flags[b] :
                     op==F_XOR ? flags[a] ^ flags[b] : !flags[a];

    assign cfg_ready = !rst && state==IDLE;
    // Configuration has priority. No point can observe a partially loaded program.
    assign in_ready = cfg_ready && loaded && !cfg_valid;
    assign out_valid = !rst && state==RETURN_DATA;
    wire issue = state==RUN && spatial && !bad_op;
    wire accepted, answer, predicate, predicate_fault;
    geo_filter alu(
        .clk(clk), .rst(rst), .in_valid(issue), .in_ready(accepted),
        .opcode(op), .x(px), .y(py), .z(pz),
        .ax(word[223:192]), .ay(word[191:160]), .az(word[159:128]),
        .bx(word[127:96]), .by(word[95:64]), .bz(word[63:32]),
        .radius_mm(word[31:0]), .out_valid(answer), .out_ready(state==WAIT_RESULT),
        .hit(predicate), .fault(predicate_fault)
    );
    wire retiring = (state==RUN && !issue) || (state==WAIT_RESULT && answer);
    wire failed = state==WAIT_RESULT ? predicate_fault : bad_op;
    wire value = state==WAIT_RESULT ? predicate : logic_hit;

    always @(posedge clk) begin
        if (rst) begin
            state <= IDLE;
            loaded <= 0;
            overflow <= 0;
            loading <= 0;
            pc <= 0;
            last_pc <= 0;
            initialized <= 0;
            fault <= 0;
            hit <= 0;
        end else if (cfg_valid && cfg_ready) begin
            if (!loading[4]) code[loading[3:0]] <= cfg_word;
            loaded <= cfg_last;
            if (cfg_last) begin
                last_pc <= loading[3:0];
                overflow <= loading[4];
                loading <= 0;
            end else if (!loading[4]) loading <= loading + 1'b1;
        end else if (in_valid && in_ready) begin
            px <= x;
            py <= y;
            pz <= z;
            initialized <= 0;
            pc <= 0;
            state <= RUN;
        end else if (issue && accepted) begin
            state <= WAIT_RESULT;
        end else if (retiring) begin
            if (failed || pc==last_pc) begin
                hit <= !failed && value;
                fault <= failed;
                state <= RETURN_DATA;
            end else begin
                initialized[dst] <= 1;
                flags[dst] <= value;
                pc <= pc + 1'b1;
                state <= RUN;
            end
        end else if (out_valid && out_ready) state <= IDLE;
    end
endmodule
