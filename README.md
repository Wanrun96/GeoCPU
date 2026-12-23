# GeoCPU 0.2

[Project map](https://github.com/Wanrun96/GeoCPU/blob/main/docs/README.md) · [Русский обзор](https://github.com/Wanrun96/GeoCPU/blob/main/README.ru.md) · [Research guide](https://github.com/Wanrun96/GeoCPU/blob/main/docs/literature/README.md) · [License](LICENSE)

**GeoCPU 0.2** introduces typed operations on points, displacements, normals and bounding boxes. This is a historical development branch. See [GeoCPU 3.0](https://github.com/Wanrun96/GeoCPU/tree/feat/geocpu-3.0) for LiDAR reconstruction and the programmable SystemVerilog core.

> **[All rights reserved](LICENSE).** You may read the code on GitHub. The commands below document the author's experiments. Building, running or reusing the code requires [written permission](https://github.com/Wanrun96/GeoCPU/issues/new?title=GeoCPU%20permission%20request), subject to applicable law and GitHub's terms.

This Rust virtual machine treats a 3D position as both a register value and a memory address. Its instruction set distinguishes points, displacements, distances, angles, area vectors, surface normals, boxes and flags. The project is part of Native Spatial Computing (NSC).

[Quick start](#quick-start) · [Instruction reference](docs/isa.md) · [Performance experiment](docs/benchmark.md)

## A roof in six instructions

Three points define a plane. In this example the roof drops 3 metres over a horizontal run of 6 metres to the east. The northern edge stays level.

```asm
POINT P0 1 0    0    20000
POINT P1 1 6000 0    17000
POINT P2 1 0    8000 20000

GNORMAL N0 P0 P1 P2
GSLOPE  A0 N0
GASPECT A1 N0
```

The three coordinates after the frame ID are east, north and up in millimetres. GeoCPU reports a slope of **26.565051°** and a downhill aspect of **90°** (east). Reversing the order of the last two points flips the normal and leaves both measurements unchanged.

The [complete roof program](examples/roof.geo) also derives the same normal from a cross product, checks a midpoint against a bounding box, rotates an edge and finds the closest stored vertex.

## Quick start

GeoCPU uses only the Rust standard library. The prototype was tested with Rust 1.85 and Cargo. From the directory containing [Cargo.toml](Cargo.toml), run the roof example and the test suite.

```sh
cargo run --locked --offline -- examples/roof.geo
cargo test --locked --offline
```

Each trace line contains the program counter, four instruction bytes, the decoded operation and its result. The first three calculations in the roof example produce the following output.

```text
0003  [13, 00, 00, 21]  GNORMAL N0 = F1 [0.447213595, 0.000000000, 0.894427191]
0004  [0C, 00, 00, 00]  GSLOPE  A0 = 26.565051 deg
0005  [0D, 01, 00, 00]  GASPECT A1 = 90.000000 deg
```

With no file argument, `cargo run --locked --offline` runs the original [0.1 demo](demo.geo). Its [trace](trace.txt) is covered by a compatibility test. To run your own program, replace `examples/roof.geo` with the path to a UTF-8 text file. Use uppercase mnemonics, whitespace-separated operands and `#` for comments.

## What the machine checks

- **Types.** The assembler accepts `GMOVE P3 P2 V0` because translation takes a position and a displacement. It rejects `GMOVE P3 P2 P1` because the last operand is another position.
- **Coordinate frames.** Every point and vector carries a caller-assigned frame ID. Mixing frames in a geometric calculation stops execution at the offending instruction.
- **Geometry.** Three collinear points have no unique plane normal. A flat roof has zero slope and no downhill aspect. A request for an undefined result returns an error with the source line and program counter.
- **Units.** A displacement has units of millimetres. The cross product of two displacements has units of square millimetres and goes into a separate register bank.

### Addressing by position

Registers containing the same position in the same frame address the same entry. This program writes through P0 and reads through P2.

```asm
POINT P0 1 2000 3000 0
POINT P1 1 2000 3000 9000
STORE P0 P1
POINT P2 1 2000 3000 0
LOAD  P3 P2
GDIST D0 P1 P3              # 0 m
```

`LOAD` requires an exact address. `GNEAR` finds the closest stored **key** in the query frame. A subsequent `LOAD` retrieves its value. Version 0.2 scans the keys in that frame. Large point clouds will require a spatial index.

## Direct Rust and interpreted execution

[GeoAlu](src/alu.rs) exposes the geometry functions directly in Rust. [Program](src/program.rs) assembles text into instructions and a literal pool. [Cpu](src/cpu.rs) executes those instructions with the same geometry functions. A host program can supply fresh input points with `Cpu::set_point` and reuse a compiled program with `Cpu::run_quiet`.

Run the [comparison](examples/compare.rs) to check agreement and measure the cost of the interpreter on 100,000 synthetic point pairs and 100,000 synthetic triangles.

```sh
cargo run --release --locked --offline --example compare
```

In the [first measured run](docs/benchmark.md), the two paths agreed on every input. The interpreter took 1.43× the direct execution time for distance and 1.17× for slope and aspect. These ratios describe one CPU and build.

## Scope

GeoCPU 0.2 is a software interpreter on a conventional CPU. Programs run sequentially. There is no hardware backend or automatic CRS transformation. Supply a local Cartesian frame with consistent units and vertical reference. For geographic coordinates, convert longitude, latitude and height to suitable metric coordinates before execution.

The [tests](tests) cover the original VM, the new instructions, integer limits, round-off, invalid geometry and frame checks. The two examples use synthetic data. Real-world LiDAR accuracy and throughput remain open research questions.

© 2026 [Anton (@Wanrun96)](https://github.com/Wanrun96) · [All rights reserved](LICENSE)
