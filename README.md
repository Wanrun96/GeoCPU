# GeoCPU

**A coordinate-native virtual machine written in Rust** · v0.1.0 · Research prototype

GeoCPU explores a question from the Native Spatial Computing (NSC) project. What can an instruction set guarantee when a 3D point is both a register value and a memory address?

Consider two survey points, one on the ground and one on a roof. A single instruction computes the displacement between them. Another applies that displacement at a different location. The program never has to extract X, Y, or Z.

```asm
POINT P0 1 0 0 150000        # Ground, 150 m above the local origin
POINT P1 1 0 0 162500        # Roof directly above P0
DELTA V0 P0 P1               # Displacement from ground to roof
POINT P2 1 10000 0 150000    # Second ground point, 10 m along X
MOVE  P3 P2 V0               # Apply the same displacement
DIST  D0 P1 P3               # Distance between roof points, 10 m
```

The assembler accepts `MOVE P3 P2 V0` because a point plus a displacement gives another point. It rejects `MOVE P3 P2 P1` because the last operand is a position. The interpreter also checks that the operands belong to the same coordinate frame.

## Quick start

GeoCPU uses only the Rust standard library. The prototype was tested with Rust 1.85 and Cargo. From the directory containing [Cargo.toml](Cargo.toml), run the bundled example and the test suite.

```sh
cargo run --offline -- demo.geo
cargo test --offline --release
```

The [demo](demo.geo) uses synthetic coordinates and prints one line per instruction. Two lines in the [full trace](trace.txt) show the vertical separation and the distance between the roof points.

```text
0003  [04, 00, 00, 01]  DIST    D0 = 12.500000 m
0008  [04, 01, 04, 03]  DIST    D1 = 10.000000 m
```

To try the shorter program above, save it as `roof.geo` and run `cargo run --offline -- roof.geo`. With no file argument, the executable runs the demo embedded at build time.

## Coordinate model

Each point or vector carries a caller-assigned frame ID (`u32`) and three signed integer components (`i64`) in millimetres. Each frame represents a local Cartesian space with orthogonal unit axes. Assign a distinct ID to each frame. The VM checks IDs for equality and relies on the caller to supply correctly aligned coordinates.

| Registers | Value | Representation |
| --- | --- | --- |
| `P0`–`P15` | Position | Frame ID and XYZ in millimetres |
| `V0`–`V15` | Displacement | Frame ID and three signed offsets in millimetres |
| `D0`–`D15` | Distance | `f64` in metres, readable through the trace and Rust API |

`DIST` computes straight-line distance in 3D. It equals the absolute height difference only when both horizontal coordinates match. Geographic coordinates in degrees require conversion to a suitable Cartesian frame before use.

## Instruction set

Use uppercase mnemonics, whitespace-separated operands, and one instruction per line. A `#` starts a comment.

| Opcode | Example | Effect |
| --- | --- | --- |
| `0x00` | `POINT P0 1 0 0 0` | Set P0 to the origin of frame 1. |
| `0x01` | `VECTOR V0 1 3000 4000 0` | Set V0 to a displacement of 3 m along X and 4 m along Y. |
| `0x02` | `DELTA V0 P0 P1` | Compute P1 minus P0. |
| `0x03` | `MOVE P2 P0 V0` | Translate P0 by V0 and write the result to P2. |
| `0x04` | `DIST D0 P0 P1` | Measure the distance between P0 and P1. |
| `0x05` | `STORE P0 P1` | Store the value of P1 at the position held in P0. |
| `0x06` | `LOAD P2 P0` | Read the point stored at the position held in P0 into P2. |

### Addressing by position

Two registers holding the same position address the same entry. The following program writes through P0 and reads through P2.

```asm
POINT P0 1 2000 3000 0
POINT P1 1 2000 3000 9000
STORE P0 P1
POINT P2 1 2000 3000 0
LOAD  P3 P2
DIST  D0 P1 P3               # 0 m, the retrieved point matches P1
```

Memory is a Rust `BTreeMap<Point, Point>` keyed by the exact tuple `(frame, x, y, z)`. A second write to the same address replaces the previous value. Changing even one coordinate by 1 mm selects a different address. An unmapped read raises an error.

## Execution and encoding

[Program::assemble](src/lib.rs) validates operands and emits four-byte instruction words. Byte 0 selects the operation. The remaining bytes hold register indices in assembly order, with unused bytes set to zero. For `POINT` and `VECTOR`, bytes 2 and 3 instead encode a little-endian index into a separate literal pool. The pool holds up to 65,536 entries.

`Cpu::run` starts at instruction zero and executes sequentially. Reusing a CPU preserves its registers and memory. Use `Cpu::default()` for a fresh machine. An uninitialized register, incompatible frame, unmapped read, or coordinate overflow stops execution at the failing instruction. Earlier writes remain visible.

## Research scope

Version 0.1 implements a software interpreter on a conventional CPU. The coordinate abstraction lives in the instruction set. The host still performs numerical arithmetic. The current version has no branches, automatic CRS transformations, nearest-neighbour queries, or hardware implementation.

The [integration tests](tests/cpu.rs) cover instruction encoding, register types, frame checks, memory addressing, overflow, numerical precision, and the roof example. Performance relative to direct Rust code remains an open question.

The next experiment is to run the same point-pair workload through GeoCPU and direct Rust, verify identical results, and measure assembly and execution time separately.
