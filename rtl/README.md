# GeoCPU 3.0 · Programmable spatial filters in SystemVerilog

[Project](../README.md) · [Rust compiler](../src/kernel.rs) · [Instruction set](../docs/isa.md) · [Verification](#verification-on-23-december-2026) · [License](../LICENSE)

[geo_core.sv](geo_core.sv) loads up to 16 instructions, retains constants across input points and executes six opcodes using a 16-bit flag register file and one [geo_filter](geo_filter.sv). The Rust host handles coordinate frames, memory and surface fitting. Only the predicate program crosses this interface.

## One millimetre at the boundary

[clip.geo](../examples/clip.geo) accepts points inside a box and outside a closed 5 m sphere. Consider rows 1 and 2 of [points.csv](../examples/points.csv), counting from zero. The first is exactly 5 m from the origin. Raising it by 1 mm changes its squared distance from 25,000,000 to 25,000,001 mm².

| Instruction after constant setup | (3000, 4000, 0) mm | (3000, 4000, 1) mm |
| --- | ---: | ---: |
| `GINSIDE F0 P0 B0` | 1 | 1 |
| `GWITHIN F1 P0 P3 R0` | 1 | 0 |
| `GNOT F1 F1` | 0 | 1 |
| `GAND F2 F0 F1` | **0** | **1** |

The core returns the last flag. The other supported Boolean operations are `GOR` and `GXOR`. The [standalone filter](#standalone-streaming-filter) handles one box or sphere test at a time. Its peak of one result per clock applies only to that pipeline. The programmable core executes one point's program before accepting the next point.

## Build and verify the core

These steps document the author's experiments. See [permissions](../LICENSE) before building or running the code.

Install Rust, Python 3 and Icarus Verilog. Add Yosys for synthesis and mapped simulation. From the project root run the following commands. The Python harness uses only the standard library.

```sh
cargo fetch --locked
cargo build --release --locked --offline
target/release/geocpu compile examples/clip.geo > target/clip.hex
python rtl/check.py
python rtl/check.py --synth
python rtl/check.py --gates
```

On Windows, the executable is `target/release/geocpu.exe`. The final command runs all three stages. It checks both modules, writes the synthesis log to `target/rtl/core-synth.log` and produces `target/rtl/core-mapped.v`. Use `XILINX_CELLS` to override the path to the simulation models.

### Programming interface

`compile` writes one 64-digit hexadecimal word per line, most significant byte first. The default origin is XYZ zero. Use `--origin-mm X Y Z` to shift constants into signed 32-bit range. The host must subtract the identical origin from input points using wide arithmetic and reject unrepresentable offsets. The compiler rejects programs with more than 16 operations after constant setup, invalid dataflow, mixed frames, unrepresentable operands and distance outputs.

| Bits | Field |
| --- | --- |
| 255–248 | Opcode from the [ISA](../docs/isa.md) |
| 247–240 | Destination flag index 0–15 |
| 239–232, 231–224 | Source flags A and B for logic. Zero for unused slots. |
| 223–128 | Three signed 32-bit XYZ offsets for the box minimum or sphere centre |
| 127–32 | Three signed 32-bit XYZ offsets for the box maximum |
| 31–0 | Unsigned sphere radius in millimetres |

Point operands are implicit. GINSIDE and GWITHIN test the current point. GAND, GOR, GXOR and GNOT use the flag indices. The compiler zeroes unused constant fields. The [example](../examples/clip.geo) produces four words and returns F2.

1. Assert synchronous `rst` for one rising edge. This clears the loaded state and all pending transactions.
2. Transfer a word on each rising edge with `cfg_ready && cfg_valid`. Assert `cfg_last` with the final word. Loading takes priority over point acceptance. A partial replacement blocks input until the final word.
3. Transfer signed XYZ on `in_valid && in_ready`. One point runs at a time. Flag initialization restarts for each point and the PC advances in order. The core waits for the predicate pipeline before reading its result.
4. Read the last instruction's decision on `out_valid && out_ready`. A stalled result remains stable. An oversized program, illegal opcode, bad register, uninitialized source or inverted box returns `fault=1, hit=0`. Reload a valid program after a configuration error.

### Verification on 23 December 2026

[Rust vectors](../examples/core_vectors.rs) use the compiler for configuration and scalar VM execution as the reference. The [testbench](tb_core.sv) also exercises malformed words, maximum program length, large origins, reset in flight, reloads and stalls. Icarus 14.0 development build produced identical RTL and mapped results for **691 decisions in 11 programs**, with 1,035 stalled cycles. The separate filter passed **4,107** cases at both levels.

Yosys 0.72+113 with `synth_xilinx -family xc7 -top geo_core -noiopad` reported zero check failures, 16 DSP48E1, 420 FDRE and 43 RAM32M cells for the complete hierarchy. This is a functional simulation and synthesis result. Board selection, pin constraints, placement, routing, timing closure and physical measurements remain open.

## Standalone streaming filter

This experiment implements the two mask-producing instructions in the [GeoCPU ISA](../docs/isa.md). It checks whether the same boundary decisions can be made with bounded-width integer logic. The Rust CLI runs on the host. This module has no instruction decoder for full programs, memory controller, board wrapper or device driver.

### Reproduce the filter-only checks

Run these commands from the repository root with Rust, Icarus Verilog and optionally Yosys on PATH. The final command includes the first two checks and can take several minutes.

```sh
sh rtl/check.sh
sh rtl/check.sh --synth
sh rtl/check.sh --gates
```

[The Rust generator](../examples/rtl_vectors.rs) emits deterministic hex records. [The testbench](tb.sv) compares ordered outputs from the [filter](geo_filter.sv) against the scalar ALU, including signed endpoints, zero radius, boundary hits, sums exceeding 64 bits, malformed bounds and invalid opcodes. It flushes a full pipeline, checks continuous operation, injects gaps and backpressure, then checks the drain for extra results.

Synthesis uses Yosys `synth_xilinx -family xc7 -noiopad`. The gate simulation uses the Xilinx cell models shipped with Yosys. Set `XILINX_CELLS` to the full path of `xilinx/cells_sim.v` if it is outside the default installation tree. The generated inputs, mapped Verilog and synthesis log are under `target/rtl/`.

### Filter interface

The host must check frames and express the point and operands relative to one shared origin. All coordinates are signed 32-bit millimetres. Use the software path if an operand does not fit. The sphere radius is unsigned 32-bit millimetres.

| Opcode | A | B | Predicate |
| --- | --- | --- | --- |
| 0x10 GINSIDE | Lower XYZ | Upper XYZ | Closed box, each axis inclusive |
| 0x15 GWITHIN | Center XYZ | Ignored | Sum of three squared offsets ≤ squared radius |

A transaction transfers at a rising clock edge when both valid and ready are high. Hold input data stable until accepted. A blocked output freezes all three stages. Synchronous active-high reset clears pending transactions. With continuous input and output ready, an input taken at edge N transfers at the output at N+3. Thereafter one result transfers per clock. Sample `hit` and `fault` only with a valid result. Unsupported opcodes and inverted bounds set `fault=1` and `hit=0`.

Each difference is computed in 33 signed bits. Its magnitude fits 32 unsigned bits, its square fits 64, and the sum fits 66. The filter compares integers without calculating a square root.

### Earlier filter validation

Icarus Verilog 12.0 passed 4,107 vectors with 1,448 stalled cycles in both RTL and mapped functional simulation. Yosys 0.52 reported zero check failures, 16 DSP48E1 cells, 267 FDRE cells and an estimated 477 logic cells. These are synthesis estimates for the filter alone. Placement, routing, timing closure, power and physical board throughput remain unmeasured.
