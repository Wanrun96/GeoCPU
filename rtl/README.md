# GeoCPU 2.3 · Streaming spatial filter

[Project](../README.md) · [Instruction set](../docs/isa.md) · [Testbench](tb.sv) · [License](../LICENSE)

The [SystemVerilog filter](geo_filter.sv) tests points against a closed box or sphere. For compound queries and a programmable instruction memory, see the [3.0 hardware guide](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md).

With a 5,000 mm radius, the [sample](../examples/points.csv) at (3000, 4000, 0) mm lies exactly on the sphere and passes. Adding 1 mm in Z puts the next sample outside. The experiment checks those inclusive boundary rules in bounded-width integer logic. The Rust CLI runs on the host. This module has no instruction decoder for full programs, memory controller, board wrapper or device driver.

## Reproduce the checks

These commands document the author’s experiments. See [permissions](../LICENSE) before building or running the code.

Run these commands from the repository root with Rust, Icarus Verilog and optionally Yosys on PATH. The final command includes the first two checks and can take several minutes.

```sh
sh rtl/check.sh
sh rtl/check.sh --synth
sh rtl/check.sh --gates
```

[The Rust generator](../examples/rtl_vectors.rs) emits deterministic hex records. [The testbench](tb.sv) compares ordered outputs from the [filter](geo_filter.sv) against the scalar ALU, including signed endpoints, zero radius, boundary hits, sums exceeding 64 bits, malformed bounds and invalid opcodes. It flushes a full pipeline, checks continuous operation, injects gaps and backpressure, then checks the drain for extra results.

Synthesis uses Yosys `synth_xilinx -family xc7 -noiopad`. The gate simulation uses the Xilinx cell models shipped with Yosys. Set `XILINX_CELLS` to the full path of `xilinx/cells_sim.v` if it is outside the default installation tree. The generated inputs, mapped Verilog and synthesis log are under `target/rtl/`.

## Interface

The host must check frames and express the point and operands relative to one shared origin. All coordinates are signed 32-bit millimetres. Use the software path if an operand does not fit. The sphere radius is unsigned 32-bit millimetres.

| Opcode | A | B | Predicate |
| --- | --- | --- | --- |
| 0x10 GINSIDE | Lower XYZ | Upper XYZ | Closed box, each axis inclusive |
| 0x15 GWITHIN | Center XYZ | Ignored | Sum of three squared offsets ≤ squared radius |

A transaction transfers at a rising clock edge when both valid and ready are high. Hold input data stable until accepted. A blocked output freezes all three stages. Synchronous active-high reset clears pending transactions. With continuous input and output ready, an input taken at edge N transfers at the output at N+3. Thereafter one result transfers per clock. Sample `hit` and `fault` only with a valid result. Unsupported opcodes and inverted bounds set `fault=1` and `hit=0`.

Each difference is computed in 33 signed bits. Its magnitude fits 32 unsigned bits, its square fits 64, and the sum fits 66. The filter compares integers without calculating a square root.

## Validation

Icarus Verilog 12.0 passed 4,107 vectors with 1,448 stalled cycles in both RTL and mapped functional simulation. Yosys 0.52 reported zero check failures, 16 DSP48E1 cells, 267 FDRE cells and an estimated 477 logic cells. These are synthesis estimates for the filter alone. Placement, routing, timing closure, power and physical board throughput remain unmeasured.
