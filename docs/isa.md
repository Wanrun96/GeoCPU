# GeoCPU instruction set · 0.2

[Project overview](../README.md) · [Assembler](../src/program.rs) · [Interpreter](../src/cpu.rs) · [Spatial ALU](../src/alu.rs)

## Coordinates and registers

All eight register banks have 16 slots, numbered 0 through 15. Slots start uninitialized. The machine reads all source values before writing a destination, so an input and output may name the same register.

| Bank | Type | Representation | Rust reader |
| --- | --- | --- | --- |
| P | Position | Frame ID and three signed 64-bit millimetre coordinates | `point` |
| V | Displacement | Frame ID and three signed 64-bit millimetre offsets | `vector` |
| D | Distance | Metres, `f64` | `distance` |
| A | Angle | Degrees, finite `f64` | `angle` |
| C | Oriented area | Frame ID and three signed 128-bit components in mm² | `area_vector` |
| N | Unit normal | Frame ID and three dimensionless `f64` components | `normal` |
| B | Closed box | Frame ID, minimum and maximum XYZ coordinates in mm | `bounds` |
| F | Flag | Boolean | `flag` |

A frame ID is an unsigned 32-bit label supplied by the caller. In trace values such as `P0 = F1 [0, 0, 0] mm`, F1 means frame 1. In the destination of `GINSIDE F1 P0 B0`, F1 means flag register 1. The input axes form a right-handed Cartesian system. Use east, north and up for terrain calculations. Frame equality checks labels only. The caller is responsible for alignment, origin, scale, epoch and vertical reference.

## Encoding

Each word has four bytes. Byte 0 identifies the operation. Byte 1 selects the result register, or the address register for STORE. Register indices are zero-based. Unused bytes and unused high bits are zero.

| Form | Byte 1 | Byte 2 | Byte 3 |
| --- | --- | --- | --- |
| Literal | Destination | Pool index low byte | Pool index high byte |
| Two registers | First | Second | 0 |
| Three registers | First | Second | Third |
| Four registers | First | Second | Third in low nibble, fourth in high nibble |

For example, `GNORMAL N0 P0 P1 P2` encodes as `13 00 00 21` in hexadecimal. The low nibble of the last byte selects P1 and its high nibble selects P2.

The assembler retains a shared pool of up to 65,536 position, vector or angle literals and a map from instruction indices to one-based source lines. Each literal instruction adds one entry. The pool index is little-endian. `Program::words()` exposes instruction words for inspection. Replaying a program also requires its pool. The current public interface accepts assembly text.

## Operations

The examples in the tables describe operand order. Register numbers can be replaced with any valid index in the same bank.

### Original operations

| Hex | Assembly | Result |
| --- | --- | --- |
| 00 | `POINT P0 1 0 0 0` | Set P0 to the origin of frame 1. |
| 01 | `VECTOR V0 1 3000 4000 0` | Set V0 to an offset of 3 m along X and 4 m along Y. |
| 02 | `DELTA V0 P0 P1` | Compute P1 minus P0 as a displacement. |
| 03 | `MOVE P2 P0 V0` | Translate P0 by V0. The alias `GMOVE` emits identical bytes. |
| 04 | `DIST D0 P0 P1` | Measure straight-line 3D distance in metres. The alias `GDIST` emits identical bytes. |
| 05 | `STORE P0 P1` | Replace the value at address P0 with the point in P1. |
| 06 | `LOAD P2 P0` | Read the exact entry at address P0 into P2. |

The trace uses MOVE and DIST for both spellings. Version 0.1 programs retain their original bytes and register conventions.

### GeoALU additions

| Hex | Assembly | Result |
| --- | --- | --- |
| 07 | `ANGLE A0 -22.5` | Load a finite angle in degrees. |
| 08 | `GMID P2 P0 P1` | Midpoint, rounded to the nearest millimetre per coordinate. |
| 09 | `GANGLE A0 V0 V1` | Unsigned angle between two nonzero displacements in [0°, 180°]. |
| 0A | `GCROSS C0 V0 V1` | Exact right-handed cross product V0 × V1. Parallel vectors produce zero. |
| 0B | `GNORMAL N0 C0` | Divide an oriented area vector by its length. Zero area raises an error. |
| 0C | `GSLOPE A0 N0` | Inclination of a plane from horizontal in [0°, 90°]. |
| 0D | `GASPECT A1 N0` | Downhill azimuth of a plane, clockwise from north in [0°, 360°). |
| 0E | `GROTATE V2 V0 V1 A0` | Rotate V0 around the oriented axis V1 by A0 using the right-hand rule. |
| 0F | `GBOUND B0 P0 P1` | Take per-axis minima and maxima of two opposite corners. |
| 10 | `GINSIDE F0 P2 B0` | Test whether P2 lies inside B0, including faces, edges and corners. |
| 11 | `GNEAR P3 P2` | Return the nearest stored address in the frame of P2. |
| 12 | `GSLOPE A0 P0 P1` | Signed inclination along P0 → P1 in [−90°, 90°]. Positive means uphill. |
| 13 | `GNORMAL N0 P0 P1 P2` | Unit normal to the ordered triangle, from (P1 − P0) × (P2 − P0). |

The assembler distinguishes the two forms of GNORMAL and GSLOPE by operand count. The current version has 20 encoded operations and two aliases.

## Geometry and precision

- **Distance and inclination.** The ALU subtracts coordinates in signed 128-bit arithmetic before converting differences to `f64`. DIST returns the 3D distance divided by 1000. Segment inclination uses `atan2(dz, hypot(dx, dy))`. Coincident points have distance zero and undefined inclination.
- **Translation and midpoint.** DELTA and MOVE check every result component against the `i64` range. GMID adds in `i128`. Exact half-millimetres round away from zero. The grid spacing describes representation precision and gives no guarantee of measurement accuracy.
- **Surface orientation.** GNORMAL on points uses two checked DELTA operations internally. Its input edges must fit the vector registers. For a normal (x, y, z), plane slope is `atan2(hypot(x, y), abs(z))`. For aspect, flip a downward normal upward, then use `atan2(x, y)` wrapped to one turn. Reversing vertex order leaves slope and aspect unchanged. Horizontal and vertical planes have no unique downhill azimuth under this convention. GASPECT reports an error for either case. Exactly collinear points have no unique normal. Nearly collinear points can yield unstable orientations with noisy data.
- **Vector angles and rotations.** GANGLE uses `atan2(length(cross), dot)`. GROTATE rejects a zero axis. Coordinate-axis rotations by exact multiples of 90° use integer permutations and signs. Other rotations use Rodrigues' formula in `f64` and round to whole millimetres at the end. Floating-point precision can affect values near a rounding boundary or the limits of `i64`. Repeated rotations may accumulate rounding error. To rotate a point around a pivot, apply DELTA from the pivot, rotate that displacement, then MOVE from the pivot.
- **Boxes.** A box may have zero width along any axis. GBOUND sorts the two corners independently on all axes. GINSIDE includes both endpoints on each axis.

## Memory and faults

Memory maps an exact address `(frame, x, y, z)` to one point in the same frame. STORE overwrites an existing entry. LOAD at a missing address fails. GNEAR considers keys only, including the query itself if stored. The interpreter uses a range of the ordered memory map to scan the query frame. It ranks candidates by exact squared distance, then ascending X, Y and Z. Three squared differences can need 130 bits, so the ALU compares a carry and a 128-bit low word. An empty frame raises an error.

`Cpu::run` and `Cpu::run_quiet` start at program counter zero and preserve registers and memory between calls. Quiet execution skips trace construction. The host can bind a position with `Cpu::set_point`. Use a fresh `Cpu::default()` for an independent run.

The assembler checks mnemonic, arity, register banks and literal syntax. The interpreter checks uninitialized reads, frame mismatches, overflow, absent addresses and undefined geometry. Execution stops at the failing instruction. It leaves that instruction's destination unchanged and preserves completed writes. Diagnostics report the one-based source line and zero-based program counter.
