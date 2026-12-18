# GeoCPU performance experiments

[Overview](../README.md) · [Distance baseline](../examples/baseline.rs) · [Packed columns](../examples/throughput.rs) · [Nearest address](../examples/neighbors.rs) · [LAS generator](../examples/las_grid.py)

The main question is how much a coordinate instruction costs once its operands are ready. The second question is when preparing those operands pays for itself.

Both sessions used Linux x86-64 on a host reporting Intel Xeon Platinum 8573C, Rust 1.85.0, LLVM 19.1.7 and the Cargo release profile with `-C target-cpu=native`. Each executable ran on one logical CPU (Linux `taskset -c 2`). Each figure is the median of seven measured passes after one warm-up. CPU frequency, cache state and other workloads were uncontrolled. The two sessions used the same deterministic workloads. Timing intervals below are observed minima and maxima.

## Ten million distances to a fixed point

The [input generator](../examples/bench/mod.rs) produces integer millimetre positions within 1 km of the center on each horizontal axis and 50 m vertically. All paths return ten million distances in metres. Allocation, generation, assembly, tracing, result comparisons and file I/O are outside the timed regions. Execution order rotates among the scalar paths and alternates between the two packed paths.

| Operation | First session, ms | Repeat, ms | Repeat min–max, ms |
| --- | ---: | ---: | ---: |
| 0.2 scalar VM, one GDIST per call | 742.253 | 738.243 | 678.502–1086.787 |
| 2.0 scalar VM, one GDIST per call | 660.433 | 656.009 | 631.716–697.940 |
| 2.0 direct checked GeoAlu | 491.567 | 503.315 | 490.625–620.302 |
| Direct Rust on Point records, local differences | 43.123 | 41.257 | 39.709–70.317 |
| Pack Point records into reusable columns | 83.865 | 117.282 | 85.454–179.285 |
| Direct Rust on prepared columns | 18.758 | 25.824 | 21.700–34.434 |
| 2.0 batch GDIST on prepared columns | 19.006 | 21.368 | 20.483–32.940 |

The scalar VM binds P1 once, updates P0, executes one already assembled instruction and reads D0 per record. The scalar ALU checks frames and takes two `hypot` calls after wide integer subtraction. The local Rust baseline assumes one known frame and safe differences in `i64`. It uses a single square root of the squared norm. The batch plan also uses one square root on local offsets and checks the frame once per block.

The two packed loops both compiled to vector instructions including `vsqrtpd` on 256-bit registers in these builds. Their ranking changed across sessions. These measurements show that a typed batch operation can approach a specialized Rust loop. They do not establish an advantage over that loop. The speedup over the interpreter combines data layout, arithmetic and dispatch changes.

Packing alone costs more than one specialized scan of the records. In the repeat session the sum of packing and one batch median is 138.650 ms. With the same block reused for six queries, the corresponding estimate is 245.490 ms against 247.542 ms for six direct record scans. This rough crossover is sensitive to noise and assumes constant per-pass cost. Measure the actual query sequence before choosing a storage layout.

For ten million entries the three `i32` columns carry 120 MB of coordinates, compared with 320 MB for `Point` records in this 64-bit build. A distance output adds 80 MB. These are payload estimates. The benchmark also holds reference and verification arrays.

The scalar VM and checked ALU agreed exactly. Both packed paths agreed element for element. The largest observed absolute difference from the checked ALU was 4.5475 × 10⁻¹³ m in both sessions. The executable checks every value with a tolerance of `1e-14 * max(1, abs(reference))` metres. The experiment measures computational agreement, independent of survey accuracy.

## Repeated nearest-address queries

A synthetic cloud contains 65,536 distinct keys, with 256 queries in the same frame. The scan implementations operate on a vector already in memory. All three returned the same address for every query in every round.

| Operation | First session, ms | Repeat, ms | Repeat min–max, ms |
| --- | ---: | ---: | ---: |
| Populate the address map | 11.447 | 11.470 | 9.926–18.079 |
| Build the k-d tree | 7.352 | 6.638 | 6.024–8.020 |
| All 256 queries on the prepared index | 0.283 | 0.284 | 0.242–1.076 |
| Scan with local i64 squared distances | 79.999 | 82.027 | 77.601–94.997 |
| Scan with full-range GeoAlu distances | 296.952 | 328.979 | 299.166–379.588 |

The sum of the repeat medians including map construction, indexing and lookups is 18.392 ms. A one-off query can be cheaper as a scan. The index is most useful when many queries share a stable set of keys. New keys invalidate that frame's index. Point distribution, ties and the frequency of writes can change the outcome. This compares a k-d tree with exhaustive scans. It does not compare competing spatial index libraries.

## End-to-end LAS filter

The [generator](../examples/las_grid.py) writes a 200,000,227-byte uncompressed LAS 1.2 file. A flat lattice has 10,000 X values and 1,000 Y values. An independent integer square-root calculation counts the lattice points inside a closed sphere of radius 5 m at the origin.

Both sessions produced **7,853,663 matches out of 10,000,000**. Median wall times were **480.146 ms** and **321.629 ms** (repeat range 311.699–470.525 ms). Each invocation includes process startup, file reads from a warmed filesystem cache, LAS decoding, conversion to millimetres, packing, predicate evaluation and summary output. Cold storage, compression and writing ten million CSV rows are outside this result. The synthetic grid measures throughput on a known input.

A separate correctness check used the 1,065 points in [laspy's simple.las fixture](https://github.com/laspy/laspy/blob/master/tests/data/simple.las) (SHA-256 `a0570ef57b685b77a6d3e3992cbdfeecdb2c3065d3780bbeaba490818258b734`). GeoCPU results were checked against laspy and NumPy for all points and per class. With a center at the mean XYZ rounded to millimetres, the 1,000 m sphere contained 236 points. A closed box from the center to the center plus 1,000 m on each axis contained 24. This small example tests decoding and row alignment. No private survey data is included.

To repeat the fixture check, install the optional Python packages `laspy` and `numpy`, download that file and run `python3 examples/verify_las.py target/release/geocpu simple.las` after building the release executable. The [check](../examples/verify_las.py) verifies the fixture hash and compares output rows and values.

## Reproduce the workloads

These shell commands assume a full Git checkout, Rust and a Linux host. Replace CPU 2 with an available CPU or omit `taskset`. Pass a smaller count as the first argument of either distance executable on a memory-constrained machine. The optional generator uses standard Python 3 and refuses to overwrite an existing file.

```sh
export RUSTFLAGS="-C target-cpu=native"
cargo build --release --locked --offline --bin geocpu --example baseline --example throughput --example neighbors
taskset -c 2 target/release/examples/baseline
taskset -c 2 target/release/examples/throughput
taskset -c 2 target/release/examples/neighbors
objdump -Cd target/release/examples/throughput | grep -E 'throughput::direct>|batch::distances>|vsqrtpd'

python3 examples/las_grid.py target/grid.las
time taskset -c 2 target/release/geocpu batch examples/radius.geo target/grid.las --las-metres --summary
```

For the LAS timings, run the last command once to warm the cache and seven more times for the median. To reproduce the scalar 0.2 result, use the same Rust flags and copy the compatible benchmark into a separate checkout.

```sh
git worktree add --detach ../geocpu-02 48d10d5f2ac345ea3ba266b230d1163cad7a2f4f
cp -R examples/baseline.rs examples/bench ../geocpu-02/examples/
(cd ../geocpu-02 && cargo build --release --locked --offline --example baseline)
taskset -c 2 ../geocpu-02/target/release/examples/baseline
```

---

## Historical 0.2 experiment on short programs

The experiment asks how much time GeoCPU spends binding positions, executing a short assembled program and reading its output, compared with calling the same Rust geometry functions directly.

```sh
cargo run --release --locked --offline --example compare
```

### Workloads

| Input | Program | Output checked |
| --- | --- | --- |
| 100,000 synthetic point pairs | GDIST | 3D distance in metres |
| 100,000 synthetic roof triangles | GNORMAL, GSLOPE, GASPECT | Plane slope and downhill azimuth in degrees |

Both paths use the same deterministic input arrays, checked GeoAlu functions and preallocated output buffers. The interpreter binds two or three points with `set_point`, runs the preassembled program with tracing disabled and reads the result registers. Generation and assembly are outside execution timings.

One full warm-up precedes 11 measured rounds on one thread. Execution order alternates. The example compares every output after each round, outside the timed region, and stops on a mismatch. A separate loop measures construction and disposal of 1,000 programs per round.

### One reference run

Linux x86-64, Intel Xeon Platinum 8573C as reported by the host, Rust 1.85.0, Cargo release profile, default compiler target settings. Times are medians per input. The ranges cover the fastest and slowest of the 11 rounds.

| Workload | Direct Rust, ns | GeoCPU, ns | Ratio of medians |
| --- | ---: | ---: | ---: |
| Distance | 38.5 (36.9–44.8) | 54.9 (50.5–62.7) | 1.43× |
| Roof slope and aspect | 141.8 (131.5–161.8) | 165.5 (155.4–204.9) | 1.17× |

Median assembly and disposal time was 157.1 ns for the distance program and 442.9 ns for the three-instruction roof program. Every measured output matched.

In this run, interpretation added 16.4 ns per point pair and 23.7 ns per triangle when comparing the medians. The relative cost was smaller for the more expensive geometry workload. Absolute timings will vary with CPU, compiler, host load and data distribution.

Because both paths call GeoAlu, their agreement tests data binding and instruction execution. The [geometry tests](../tests/geometry.rs) independently check known angles, all four aspect quadrants, reversed point order, degenerate inputs and extreme coordinate values. This experiment evaluates a CPU interpreter. It cannot predict hardware acceleration, real LiDAR throughput or the performance of a spatial index.
