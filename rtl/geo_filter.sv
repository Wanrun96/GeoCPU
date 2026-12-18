`timescale 1ns/1ps
// One GeoCPU predicate per beat. Coordinates share a frame and tile origin.
// GINSIDE consumes sorted bounds. GWITHIN consumes a center and a radius.
module geo_filter (
    input  wire clk, rst,
    input  wire in_valid,
    output wire in_ready,
    input  wire [7:0] opcode,
    input  wire signed [31:0] x, y, z,
    input  wire signed [31:0] ax, ay, az,
    input  wire signed [31:0] bx, by, bz,
    input  wire [31:0] radius_mm,
    output wire out_valid,
    input  wire out_ready,
    output reg  hit,
    output reg  fault
);
    localparam [7:0] GINSIDE = 8'h10, GWITHIN = 8'h15;
    reg [2:0] valid;
    assign out_valid = !rst && valid[2];
    // Freeze all stages when the final result is blocked.
    assign in_ready = !rst && (!valid[2] || out_ready);

    function automatic [31:0] magnitude(input signed [31:0] p, q);
        reg signed [32:0] delta;
        begin
            delta = {p[31],p} - {q[31],q};
            magnitude = delta[32] ? -delta[31:0] : delta[31:0];
        end
    endfunction

    reg [31:0] dx, dy, dz, r;
    reg [63:0] xx, yy, zz, rr;
    reg box1, box2, sphere1, sphere2, err1, err2;
    wire [65:0] norm2 = {2'b0,xx} + {2'b0,yy} + {2'b0,zz};
    always @(posedge clk) begin
        if (rst) begin
            valid <= 0;
            hit <= 0;
            fault <= 0;
        end else if (in_ready) begin
            valid <= {valid[1:0], in_valid};
            // Stage 1. Widen before subtracting opposite signed endpoints.
            dx <= magnitude(x,ax);
            dy <= magnitude(y,ay);
            dz <= magnitude(z,az);
            r <= radius_mm;
            box1 <= (ax <= x && x <= bx && ay <= y && y <= by && az <= z && z <= bz);
            sphere1 <= opcode == GWITHIN;
            err1 <= (opcode != GINSIDE && opcode != GWITHIN)
                 || (opcode == GINSIDE && (ax > bx || ay > by || az > bz));
            // Stage 2. Unsigned 32 by 32 bit products.
            xx <= dx * dx;
            yy <= dy * dy;
            zz <= dz * dz;
            rr <= r * r;
            box2 <= box1;
            sphere2 <= sphere1;
            err2 <= err1;
            // Stage 3. Preserve both carry bits when summing three squares.
            hit <= !err2 && (sphere2 ? norm2 <= {2'b0,rr} : box2);
            fault <= err2;
        end
    end
endmodule
