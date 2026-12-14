# Measuring interpreter overhead

[GeoCPU](../README.md) · [Benchmark source](../examples/compare.rs)

The experiment asks how much time GeoCPU spends binding positions, executing a short assembled program and reading its output, compared with calling the same Rust geometry functions directly.

```sh
cargo run --release --locked --offline --example compare
```

## Workloads

| Input | Program | Output checked |
| --- | --- | --- |
| 100,000 synthetic point pairs | GDIST | 3D distance in metres |
| 100,000 synthetic roof triangles | GNORMAL, GSLOPE, GASPECT | Plane slope and downhill azimuth in degrees |

Both paths use the same deterministic input arrays, checked GeoAlu functions and preallocated output buffers. The interpreter binds two or three points with `set_point`, runs the preassembled program with tracing disabled and reads the result registers. Generation and assembly are outside execution timings.

One full warm-up precedes 11 measured rounds on one thread. Execution order alternates. The example compares every output after each round, outside the timed region, and stops on a mismatch. A separate loop measures construction and disposal of 1,000 programs per round.

## One reference run

Linux x86-64, Intel Xeon Platinum 8573C as reported by the host, Rust 1.85.0, Cargo release profile, default compiler target settings. Times are medians per input. The ranges cover the fastest and slowest of the 11 rounds.

| Workload | Direct Rust, ns | GeoCPU, ns | Ratio of medians |
| --- | ---: | ---: | ---: |
| Distance | 38.5 (36.9–44.8) | 54.9 (50.5–62.7) | 1.43× |
| Roof slope and aspect | 141.8 (131.5–161.8) | 165.5 (155.4–204.9) | 1.17× |

Median assembly and disposal time was 157.1 ns for the distance program and 442.9 ns for the three-instruction roof program. Every measured output matched.

In this run, interpretation added 16.4 ns per point pair and 23.7 ns per triangle when comparing the medians. The relative cost was smaller for the more expensive geometry workload. Absolute timings will vary with CPU, compiler, host load and data distribution.

Because both paths call GeoAlu, their agreement tests data binding and instruction execution. The [geometry tests](../tests/geometry.rs) independently check known angles, all four aspect quadrants, reversed point order, degenerate inputs and extreme coordinate values. This experiment evaluates a CPU interpreter. It cannot predict hardware acceleration, real LiDAR throughput or the performance of a spatial index.
