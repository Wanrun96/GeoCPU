# GeoCPU project map

[Project](../README.md) · [По-русски](../README.ru.md) · [Literature](literature/README.md) · [Cite GeoCPU](../CITATION.cff) · [License](../LICENSE)

GeoCPU explores **Native Spatial Computing**. A position carries a frame identifier and three integer coordinates. The same value can identify a location in memory, define a triangle or act as a search query. Follow one row below to see how each version uses that idea.

## Versions

| Branch | Rust VM opcodes | Where to start | What to check |
| --- | ---: | --- | --- |
| [3.0 · development](https://github.com/Wanrun96/GeoCPU/tree/feat/geocpu-3.0) | 34 | [Building reconstruction](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/guide-3.0.md) | How ten roof returns produce two planes, a ridge and a closed mesh |
| [2.3 · surfaces](https://github.com/Wanrun96/GeoCPU/tree/feat/surfaces-2.3) | 29 | [Surface analysis](https://github.com/Wanrun96/GeoCPU/blob/feat/surfaces-2.3/docs/point-clouds.md#local-surface-analysis) | Why a single plane fits a roof face and fails at a ridge |
| [2.0 · point clouds](https://github.com/Wanrun96/GeoCPU/tree/feat/geocpu-2.0) | 26 | [Batch execution](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-2.0/docs/point-clouds.md) | How a one-millimetre change at a sphere boundary changes the result |
| [0.2 · main](../README.md) | 20 | [Geometry interpreter](guide-0.2.md) | How typed registers distinguish a point, a displacement and a surface normal |

Counts refer to distinct encoded operations. For example, `MOVE` and `GMOVE` share an opcode. The [3.0 FPGA core](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md) accepts six operations and stores up to 16 instructions per filter program.

## Read the source by question

| Question | Follow the implementation | Check the result |
| --- | --- | --- |
| What does `GNORMAL N0 P0 P1 P2` mean? | [Assembler](../src/program.rs) · [Interpreter](../src/cpu.rs) · [Geometry](../src/alu.rs) | [0.2 geometry tests](../tests/geometry.rs) |
| What happens when two addresses tie? | [3.0 GeoRAM](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/memory.rs) · [K nearest addresses](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/isa.md#k-nearest-addresses) | [Tie example](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/knn.geo) · [Exhaustive search](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/verify_knn.py) |
| Which points become a building? | [Local fits](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/robust.rs) · [Roof mesh](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/roof.rs) · [Volume](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/building.rs) | [Synthetic geometry](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/tests/roofs.rs) · [Illinois evaluation](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#geocpu-30-reconstruction) |
| Which instructions run on the FPGA? | [Filter source](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/clip.geo) · [Compiler](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/kernel.rs) · [Core](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/geo_core.sv) | [Reference vectors](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/core_vectors.rs) · [Testbench](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/tb_core.sv) |

## Open questions

These are proposed checks for the research prototype.

1. **Can the detector transfer to another survey?** Freeze the thresholds before testing a geographically separate area. Report precision and recall by site, roof pitch and return density. In the [Illinois holdout](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#geocpu-30-reconstruction), one node accounts for 7,982 of the 8,246 missed building points.
2. **Does a mesh represent one building?** Match connected components to independent footprints. Count splits and merges, then compare roof slopes and volumes with surveyed measurements. The [existing mesh check](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/verify_buildings.py) tests directed edges and volume consistency.
3. **What does hardware execution cost?** After placement and routing, record the board, clock rate and resource use. Measure accepted points per second, transfer time and power for the same filter as the CPU run. The [current hardware results](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md#verification-on-23-december-2026) cover synthesis and functional simulation.

For reproducible citations, record the version and commit. The [implementation evaluated in the 3.0 report](https://github.com/Wanrun96/GeoCPU/tree/aedbaa68624cea4e411863b8a75f580eb0e3454e) is available as a fixed snapshot.
