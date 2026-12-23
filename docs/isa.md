# GeoCPU instruction set · 3.0

[Project overview](../README.md) · [Assembler](../src/program.rs) · [Interpreter](../src/cpu.rs) · [Spatial ALU](../src/alu.rs)

GeoCPU 3.0 implements 34 opcodes. The [Boolean instructions and robust fit](#boolean-operations-and-robust-fitting) extend the 2.3 instruction set. All encodings through `1C` retain their meanings. The [programmable FPGA core](../rtl/README.md) runs the six mask operations with constants supplied by the compiler.

## Coordinates and registers

All nine register banks have 16 slots, numbered 0 through 15. Slots start uninitialized. The machine reads all source values before writing a destination, so an input and output may name the same register.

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
| R | Radius | Unsigned 32-bit millimetres | `radius` |

A frame ID is an unsigned 32-bit label supplied by the caller. In trace values such as `P0 = F1 [0, 0, 0] mm`, F1 means frame 1. In the destination of `GINSIDE F1 P0 B0`, F1 means flag register 1. The input axes form a right-handed Cartesian system. Use east, north and up for terrain calculations. Frame equality checks labels only. The caller is responsible for alignment, origin, scale, epoch and vertical reference.

## Encoding

Each word has four bytes. Byte 0 identifies the operation. Byte 1 selects the result register, the address register for STORE or both result registers for GFIT and GRFIT. Register indices are zero-based. Unused bytes and unused high bits are zero.

| Form | Byte 1 | Byte 2 | Byte 3 |
| --- | --- | --- | --- |
| Literal | Destination | Pool index low byte | Pool index high byte |
| Two registers | First | Second | 0 |
| GKNN | First destination P | Query P | Unsigned count 1–16 |
| GFIT | N in low nibble, D in high nibble | Query P | Unsigned count 3–255 |
| GRFIT | N in low nibble, D in high nibble | P in low nibble, R in high nibble | Unsigned count 3–255 |
| Three registers | First | Second | Third |
| Four registers | First | Second | Third in low nibble, fourth in high nibble |
| Jump | Flag index for conditional jumps, otherwise 0 | Target PC low byte | Target PC high byte |
| HALT | 0 | 0 | 0 |

For example, `GNORMAL N0 P0 P1 P2` encodes as `13 00 00 21` in hexadecimal. The low nibble of the last byte selects P1 and its high nibble selects P2.

The assembler retains a shared pool of up to 65,536 position, vector, angle or radius literals and a map from instruction indices to one-based source lines. Each literal instruction adds one entry. The pool index is little-endian. `Program::words()` exposes instruction words for inspection. Replaying a program also requires its pool. The current public interface accepts assembly text.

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

The assembler distinguishes the two forms of GNORMAL and GSLOPE by operand count. Version 2.0 retains all twenty previous encodings and both aliases.

### Radius queries and control flow

| Hex | Assembly | Result |
| --- | --- | --- |
| 14 | `RADIUS R0 5000` | Load a radius of 5000 mm. Zero is valid. |
| 15 | `GWITHIN F0 P0 P1 R0` | Set F0 if P0 lies inside or on the sphere centered on P1. |
| 16 | `JMP exit` | Continue at the instruction addressed by exit. |
| 17 | `JTRUE F0 step` | Branch to step if F0 is true. |
| 18 | `JFALSE F0 exit` | Branch to exit if F0 is false. |
| 19 | `HALT` | End this run with PC equal to the program length. |

A label such as `step:` occupies a line by itself and emits no word. Labels start with an ASCII letter or underscore, followed by ASCII letters, digits or underscores. Names are case-sensitive. Duplicate names, unresolved targets and referenced indices above 65535 are assembly errors. Branches encode absolute word indices. A label immediately after the final word is a valid exit if it fits. A conditional branch reads an initialized flag. If the branch is not taken, the next PC is the current PC plus one.

In [walk.geo](../examples/walk.geo), `JTRUE F0 step` at PC 6 encodes as `17 00 04 00`. It jumps to PC 4 twice, then falls through at 6 m. The whole program executes 15 instructions, including HALT.

The default instruction allowance is the greater of 1,000,000 and the program length. `run_limited` and `run_inspected` accept an explicit allowance. Each executed instruction, including jumps and HALT, consumes one unit. Exhaustion stops before the next instruction. Programs that reach the end exactly on budget succeed. The trace callback receives only completed instructions. The inspection callback sees the updated register file and the PC of the completed instruction. `Program::source_line` maps this PC back to the source.

### K nearest addresses

| Hex | Assembly | Result |
| --- | --- | --- |
| 1A | `GKNN P5 P0 3` | Read P0 and write the three nearest distinct addresses to P5, P6 and P7 in ascending rank. |

The example encodes as `1A 05 00 03`. The last byte is an immediate count. The assembler accepts 1 through 16 and checks that the register range ends at or before P15. For example, `GKNN P0 P0 16` uses byte `10` in hexadecimal and reads the old P0 before writing any register. One search consumes one instruction, including when it writes the entire bank.

Ranking uses the same exact squared distances and X, Y, Z tiebreaker as GNEAR. An exact match is included. Two STOREs at the same address count once. Use LOAD on each returned address to fetch its current value. Only keys in the query frame participate.

If the query is uninitialized or the frame holds fewer than K keys, execution stops at GKNN with every destination unchanged. On success the trace lists all assignments on one line separated by ` | `. The [example](../examples/knn.geo) shows two equal distances. The [tests](../tests/knn.rs) cover source overlap, exact order, atomic failure and validation of the destination range.

The variable-length Rust API `GeoRam::nearest_k(query, k)` returns a vector of up to K keys. Zero K and an empty frame are errors. K = 1 uses the existing nearest search. For larger K, one max-heap holds at most `min(k, distinct keys)` candidates across the pending buffer and every tree. Until the heap fills, both sides of each split must be searched. Afterwards the far side is skipped only when the squared distance to the splitting plane is strictly greater than the worst retained squared distance. Equal distances can still change the order. The heap is sorted before returning the keys.

### Local plane fitting

| Hex | Assembly | Result |
| --- | --- | --- |
| 1B | `GFIT N1 D2 P3 16` | Fit a plane to the 16 nearest distinct addresses of P3. Store the unit normal in N1 and RMS perpendicular residual in D2, in metres. |
| 1C | `GPLANAR F4 D2 R0` | Set F4 when D2 is at most the tolerance in R0 converted to metres. |

These examples encode as `1B 21 03 10` and `1C 04 02 00`. GFIT reads the same ranked keys as GKNN, including an exact match when present. Its full count byte can request more points than the P bank can store. Each instruction consumes one step. GFIT faults before writing either destination when the query is uninitialized, the frame has fewer than K keys or the fit has no unique normal. A successful trace contains both assignments. GPLANAR compares an existing distance register with a radius. It uses no implicit fit state.

[GeoAlu::fit_plane](../src/surface.rs) accepts a same-frame slice, weighting each observation equally. `GeoRam::fit_plane(query, k)` obtains K unique keys first. The Rust APIs accept at least three observations, return an error for invalid inputs and return `Ok(None)` for ambiguous fits. Only the instruction limits K to 255.

The implementation subtracts an integer origin before converting to binary64. A symmetric 3 × 3 scatter matrix represents the centred offsets. Jacobi rotations give the unit eigenvector with the smallest eigenvalue. If the two lowest eigenvalues differ by at most 10⁻¹² times the trace, the normal is ambiguous. This rules out coincident points, lines and isotropic samples. The sign is chosen towards positive Z, then positive X and Y for vertical planes. Ordered triangle GNORMAL keeps its original orientation convention.

RMS is the square root of the mean of the K squared perpendicular distances to the centroid plane. The fit recomputes these distances directly. To suppress roundoff on exact planes, projections within 32 binary64 epsilons of the local coordinate scale are set to zero, capped at 10⁻⁹ mm. Neighbour ranking remains exact. Plane fitting is floating-point and sensitive to outliers. Three noncollinear observations always define a plane, so use larger K to evaluate roughness. The [example](../examples/fit.geo) uses six points.

### Boolean operations and robust fitting

| Hex | Assembly | Result |
| --- | --- | --- |
| 1D | `GAND F2 F0 F1` | Both inputs are true. |
| 1E | `GOR F2 F0 F1` | At least one input is true. |
| 1F | `GXOR F2 F0 F1` | Exactly one input is true. |
| 20 | `GNOT F1 F1` | Invert the old value of F1. |
| 21 | `GRFIT N1 D2 P3 R4 16` | Use R4 as the inlier distance for 16 neighbours of P3. Store the fitted unit normal and inlier RMS. |

Boolean instructions read both binary operands even if the first determines the result. Uninitialized flags fault before a write. GRFIT encodes the example as `21 21 43 10`. It requires all K neighbours, a stable plane and a strict majority of inliers. Failure leaves both destinations intact. The query selects neighbours and need not be an inlier.

[RANSAC](../src/robust.rs) enumerates triples for up to nine points. For larger sets it draws 64 triples with a fixed seed and skips repeated indices. It discards degenerate planes, counts perpendicular distances within the inclusive tolerance and breaks support ties by squared residual sum. Orthogonal regression and membership updates repeat until the inlier set stabilizes, for at most eight refits. `GeoAlu::ransac` exposes the supporting indices without imposing the instruction's majority requirement. The CLI's adaptive local analysis has separate [query support rules](guide-3.0.md).

### Compiling a batch

A [batch plan](../src/batch.rs) reserves P0 for the input stream. It executes constant POINT, RADIUS and GBOUND setup once, then applies one final operation to every record. Destination registers must be well typed. The returned array contains the values that the final instruction would write to the destination on each invocation.

| Last instruction | Constant operands | Output |
| --- | --- | --- |
| `GDIST D0 P0 P1` | Center P1 | 3D metres as f64 |
| `GWITHIN F0 P0 P1 R0` | Center P1 and radius R0 | One byte per row, 0 or 1 |
| `GINSIDE F0 P0 B0` | Box B0 | One byte per row, 0 or 1 |

The [Kernel compiler](../src/kernel.rs) used by `batch` also accepts sequences of GINSIDE, GWITHIN and Boolean operations. Each predicate reads the stream from P0. All constant setup precedes the first predicate. The compiler checks frame consistency and flag initialization. The final destination selects the output. [clip.geo](../examples/clip.geo) keeps points inside a box and outside a closed sphere. GDIST must stand alone after setup. Any write to P0, use of P0 during setup, memory access or control flow fails compilation. The original interpreter remains available for full programs.

Each [PointBlock](../src/batch.rs) stores a frame, a signed 64-bit XYZ origin and three contiguous arrays of signed 32-bit offsets. All coordinates use integer millimetres. Appending a point outside the representable range leaves the block unchanged. The command-line reader starts a new block at that point. Library callers can use `clear` to rebase an empty or consumed block. The query checks frame equality and the length of any caller-supplied output buffer.

For a local center, GDIST takes one square root of the sum of squares in binary64. Its last bits can differ from scalar hypot. GDIST and the local GWITHIN path convert signed offsets to four binary64 lanes before subtraction and process the tail scalarly. With a distant center the plan falls back to scalar arithmetic. GINSIDE clips bounds to the representable tile domain and returns all zeroes on an empty intersection.

The scalar GWITHIN comparison uses exact integer squared distances. The packed loop also gives exact decisions. For a local center and radius at most 2²⁶ mm, the threshold is at most 2⁵². All integer partial sums through that threshold plus one are exactly representable in binary64. A larger nonnegative term or sum cannot round down past that threshold. For larger radii or nonlocal centers the integer implementation handles each row. The [RTL subset](../rtl/README.md) implements both predicates using only integer logic.

## Geometry and precision

- **Distance and inclination.** The ALU subtracts coordinates in signed 128-bit arithmetic before converting differences to `f64`. DIST returns the 3D distance divided by 1000. Segment inclination uses `atan2(dz, hypot(dx, dy))`. Coincident points have distance zero and undefined inclination.
- **Translation and midpoint.** DELTA and MOVE check every result component against the `i64` range. GMID adds in `i128`. Exact half-millimetres round away from zero. The grid spacing describes representation precision and gives no guarantee of measurement accuracy.
- **Surface orientation.** GNORMAL on points uses two checked DELTA operations internally. Its input edges must fit the vector registers. For a normal (x, y, z), plane slope is `atan2(hypot(x, y), abs(z))`. For aspect, flip a downward normal upward, then use `atan2(x, y)` wrapped to one turn. Reversing vertex order leaves slope and aspect unchanged. Horizontal and vertical planes have no unique downhill azimuth under this convention. GASPECT reports an error for either case. Exactly collinear points have no unique normal. Nearly collinear points can yield unstable orientations with noisy data.
- **Vector angles and rotations.** GANGLE uses `atan2(length(cross), dot)`. GROTATE rejects a zero axis. Coordinate-axis rotations by exact multiples of 90° use integer permutations and signs. Other rotations use Rodrigues' formula in `f64` and round to whole millimetres at the end. Floating-point precision can affect values near a rounding boundary or the limits of `i64`. Repeated rotations may accumulate rounding error. To rotate a point around a pivot, apply DELTA from the pivot, rotate that displacement, then MOVE from the pivot.
- **Boxes.** A box may have zero width along any axis. GBOUND sorts the two corners independently on all axes. GINSIDE includes both endpoints on each axis.

## Memory and faults

Memory maps an exact address `(frame, x, y, z)` to one point in the same frame. STORE overwrites an existing entry. LOAD at a missing address fails. GNEAR considers all keys stored so far in the query frame, including the query itself if stored. An empty frame raises an error. The search ranks candidates by exact squared distance, then ascending X, Y and Z. Three squared differences can need 130 bits, so the ALU compares a carry and a 128-bit low word.

[GeoRAM 2.1](../src/memory.rs) keeps the values in one ordered map per frame. Its index contains addresses only. GNEAR, GKNN and GFIT use the same search and update thresholds.

- Up to 16 keys, GNEAR scans the map. A larger frame builds its first balanced k-d tree on demand. Bulk loading before the first search populates only the map.
- After indexing, a new key goes into that frame's buffer. Replacing a value leaves the buffer and trees unchanged. With fewer than 64 pending keys, GNEAR scans the buffer and searches the trees with one shared best candidate. It visits branches that can tie the best distance.
- With at least 64 pending keys, the next search indexes them. Starting with the smallest tree, it merges any tree smaller than twice the incoming group, growing the group after each merge. The remaining trees stay in place. Adjacent tree sizes differ by at least a factor of two.
- If an uninterrupted burst reaches 64 keys and exceeds half the largest tree, every tree would merge. GeoRAM releases that index and resumes bulk loading. The next GNEAR rebuilds from the map.

`GeoRam::prepare(frame)` explicitly combines the frame's keys into one tree for repeated searches. It skips work for small frames and for a current single tree. Preparation is optional. LOAD, GNEAR, GKNN and GFIT see each successful STORE immediately. See the [station program](../examples/stations.geo) and [update measurements](benchmark.md#nearest-address-queries-after-writes).

`Cpu::run` and `Cpu::run_quiet` start at program counter zero and preserve registers and memory between calls. Quiet execution skips trace construction. The host can bind a position with `Cpu::set_point`. Use a fresh `Cpu::default()` for an independent run.

The assembler checks mnemonic, arity, register banks and literal syntax. The interpreter checks uninitialized reads, frame mismatches, overflow, absent addresses and undefined geometry. Execution stops at the failing instruction. It leaves that instruction's destination unchanged and preserves completed writes. Diagnostics report the one-based source line and zero-based program counter.
