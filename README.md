# GeoCPU

[По-русски](README.ru.md) · [Project map](docs/README.md) · [Research](docs/literature/README.md) · [Cite GeoCPU](CITATION.cff) · [License](LICENSE)

**GeoCPU is a Rust virtual machine for 3D geometry. A point can be a memory address.** A program can use a survey station’s coordinates to look up a point on the roof above it, then measure the height.

**[Explore GeoCPU 3.0 →](https://github.com/Wanrun96/GeoCPU/tree/feat/geocpu-3.0)** The development branch reconstructs buildings from LiDAR point clouds and compiles spatial filters for a programmable SystemVerilog core. **This branch, `main`, contains [GeoCPU 0.2](docs/guide-0.2.md)**, the geometry interpreter with 20 opcodes.

## A building from ten roof samples

![GeoCPU 3.0 synthetic gable. Two planes meet at a 10 m ridge above an 8 m by 3 m footprint. Eaves are 8 m high. Volume is 216 cubic metres.](docs/gable.svg)

In the [3.0 sample cloud](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/surface/cloud.csv), ten points lie on the roof and six on nearby level ground. [Separate ground controls](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/surface/ground.csv) set the base at zero. The two roof planes meet at 10 m, with both eaves at 8 m. The mean height is 9 m, so the volume is **24 m² × 9 m = 216 m³**.

[Follow the reconstruction](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/guide-3.0.md) · [Inspect the geometry test](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/tests/roofs.rs) · [Output formats](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/guide-3.0.md#output-files)

## How a point becomes an address

This example works in 0.2. The first number after a point register is its frame ID. The other three are east, north and up in millimetres.

```asm
POINT P0 1 2000 3000 0
POINT P1 1 2000 3000 9000
STORE P0 P1
POINT P2 1 2000 3000 0
LOAD  P3 P2
GDIST D0 P0 P3
```

`P0` and `P2` contain the same address, `(1, 2000, 3000, 0)`. The value stored there is a point 9 m higher. `LOAD` retrieves that point into `P3` and `GDIST` writes **9 m** to `D0`. With a different frame ID, the same XYZ would address a different entry.

The [six-instruction roof example](docs/guide-0.2.md#a-roof-in-six-instructions) measures a plane's slope and downhill direction. The [instruction set](docs/isa.md) explains register types, units and failure cases. The [project map](docs/README.md#versions) traces how this idea developed into spatial indexing in 2.0 and local plane fitting in 2.3.

## What has been tested?

| Experiment | Recorded result | Scope |
| --- | --- | --- |
| [Nearest neighbours](https://github.com/Wanrun96/GeoCPU/blob/feat/surfaces-2.3/docs/benchmark.md#k-nearest-addresses-on-usgs-lidar) | All 15,360 result ranks matched exhaustive search | Two USGS LiDAR samples from California |
| [3.0 roof candidates](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#geocpu-30-reconstruction) | **97.70% precision · 65.48% recall** | 107,945 held-out points from one Illinois survey, compared with LAS building class 6 |
| [FPGA verification](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md) | 691 decisions across 11 programs matched the Rust reference | RTL and post-synthesis simulation. Board measurements are pending. |

The Illinois scores count individual points. Building outlines and volumes still need independent survey measurements. See the [research questions](docs/README.md#open-questions) and [32 references](docs/literature/geocpu.bib).

## Author and permissions

© 2026 [Anton (@Wanrun96)](https://github.com/Wanrun96) · [All rights reserved](LICENSE)

You may read the source, examples and documentation on GitHub. Building, running, copying, modifying, redistributing or incorporating GeoCPU into another project requires prior written permission. Rights under applicable law and the [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#d-user-generated-content), including forks on GitHub, remain in effect.

[Request permission](https://github.com/Wanrun96/GeoCPU/issues/new?title=GeoCPU%20permission%20request) with the version and intended use. Issues are public, so leave out confidential details.
