# GeoCPU 2.3

[По-русски](README.ru.md) · [Examples](examples/README.md) · [Instruction set](docs/isa.md) · [LiDAR evaluation](docs/benchmark.md#surface-analysis-on-illinois-lidar) · [Research](docs/literature/README.md) · [License](LICENSE)

**GeoCPU 2.3 is a Rust virtual machine for 3D geometry and LiDAR surface analysis.** A point can be a memory address. `GKNN` finds nearby addresses, `GFIT` estimates a plane and `GPLANAR` checks the fit against a tolerance.

This branch measures local surface patches. See [GeoCPU 3.0](https://github.com/Wanrun96/GeoCPU/tree/feat/geocpu-3.0) for building reconstruction, LAZ and COPC input and the programmable FPGA core. [Compare versions](https://github.com/Wanrun96/GeoCPU/blob/main/docs/README.md).

## Why does the ridge fail the plane test?

The [point cloud tools](docs/point-clouds.md) read integer CSV and uncompressed metric LAS 1.2–1.4. They can filter points by radius or bounding box, find the *k* nearest neighbours and fit a plane to a neighbourhood.

In the [two-slope example](examples/surface), GeoCPU estimates height from ground controls and fits a plane to the six points nearest each query. On either roof face, all six points lie on one plane. At the ridge, they span both faces. The root mean square distance to the fitted plane rises to **471 mm**, above the **100 mm** threshold.

| Query location | Downhill direction | Local classification |
| --- | --- | --- |
| West face | 270° west | `roof_candidate` |
| East face | 90° east | `roof_candidate` |
| Ridge | Undefined | `rough` |
| Level ground | Undefined | `terrain_candidate` |

These labels describe small patches. The [Illinois LiDAR evaluation](docs/benchmark.md#surface-analysis-on-illinois-lidar) compares them with survey classifications and documents missed points and false positives.

## How steep is the roof?

The [roof example](examples/roof.geo) starts with three survey points. From `P0`, the roof drops 3 m over 6 m to the east. A point 8 m to the north sits at the same height as `P0`.

![Roof plane through P0, P1 and P2. Its normal N0 gives a slope of 26.565051 degrees and a downhill direction of 90 degrees east.](docs/roof.svg)

```asm
POINT P0 1 0    0    20000
POINT P1 1 6000 0    17000
POINT P2 1 0    8000 20000

GNORMAL N0 P0 P1 P2
GSLOPE  A0 N0
GASPECT A1 N0
```

The `1` selects a coordinate frame. The next three numbers are east, north and up in millimetres. `GNORMAL` finds a unit vector perpendicular to the roof. From that vector, `GSLOPE` measures the **26.565051°** incline and `GASPECT` gives the downhill direction, **90° clockwise from north**.

## How can a point be an address?

`P0` holds a station on the ground. `P1` holds a point on the roof directly above it. The program writes through `P0` and reads through a different register, `P2`.

```asm
POINT P0 1 2000 3000 0
POINT P1 1 2000 3000 9000
STORE P0 P1
POINT P2 1 2000 3000 0
LOAD  P3 P2
GDIST D0 P0 P3
```

The frame and all three coordinates match, so `LOAD` retrieves the roof point. The distance in `D0` is **9 m**. When the exact address is unknown, `GNEAR` finds the nearest stored address in the same frame.

The [assembler](src/program.rs) checks operand types. The [interpreter](src/cpu.rs) rejects calculations that mix coordinate frames. Both examples use local Cartesian coordinates. GeoCPU expects geographic coordinates to be projected into a metric frame first.

## Further reading

- The [2.3 guide](docs/guide-2.3.md) covers instruction traces, branches, batch execution and GeoRAM indexing.
- The [SystemVerilog filter](rtl/README.md) implements two spatial predicates. The [3.0 branch](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md) adds a programmable core.
- The [research guide](docs/literature/README.md) connects published methods to the experiments on this branch. See [26 references in BibTeX](docs/literature/geocpu.bib) or [cite GeoCPU 2.3](CITATION.cff).

## Author and permissions

© 2026 [Anton (@Wanrun96)](https://github.com/Wanrun96) · [All rights reserved](LICENSE)

You may read the source, examples and documentation on GitHub. Building, running, copying, modifying, redistributing or incorporating GeoCPU into another project requires prior written permission. Rights under applicable law and the [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#d-user-generated-content), including forks on GitHub, remain in effect.

[Request permission](https://github.com/Wanrun96/GeoCPU/issues/new?title=GeoCPU%20permission%20request) with the version and intended use. Issues are public, so leave out confidential details.
