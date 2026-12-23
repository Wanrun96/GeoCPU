# GeoCPU 3.0

[По-русски](README.ru.md) · [Examples](examples/README.md) · [Instruction set](docs/isa.md) · [Benchmarks](docs/benchmark.md) · [Research](docs/literature/README.md) · [License](LICENSE)

**GeoCPU is a Rust virtual machine for 3D geometry where a point can be a memory address.** Its 34 opcodes include nearest-neighbour searches, plane fitting and Boolean operations. The Rust host reconstructs buildings from LiDAR point clouds. A separate [SystemVerilog core](rtl/README.md) executes six spatial and Boolean operations.

This is the **3.0 development branch**. [Compare versions](https://github.com/Wanrun96/GeoCPU/blob/main/docs/README.md) or read the [0.2 interpreter on `main`](https://github.com/Wanrun96/GeoCPU/tree/main).

## From roof samples to a building

![Ten synthetic roof samples define a gable with an 8 m by 3 m footprint, eaves at 8 m and ridge at 10 m. Its volume is 216 cubic metres.](docs/gable.svg)

The [sample cloud](examples/surface/cloud.csv) contains ten roof points and six nearby ground points. [Four separate controls](examples/surface/ground.csv) set the ground height. The two roof planes meet along a 3 m ridge. The footprint is **24 m²** and the mean height is 9 m, giving **216 m³**. The [regression test](tests/roofs.rs) checks the ridge, footprint, volume and mesh edges.

<details>
<summary>Reconstruction command and output files</summary>

This records the author's experiment. Running it requires [permission](LICENSE). Use the repository root on this branch with Rust and Cargo. The output directory must be new.

```sh
cargo run --release --locked -- reconstruct examples/surface/cloud.csv target/gable-demo --ground examples/surface/ground.csv
```

The [output directory](docs/guide-3.0.md#output-files) contains an offline viewer in `index.html`, a mesh in `model.obj` and five CSV files. The [3.0 guide](docs/guide-3.0.md) covers build steps, coordinate units, parameters and model limits.

</details>

## Where the computation happens

| Task | Entry point | What to look for |
| --- | --- | --- |
| Address a point | [GeoRAM](src/memory.rs) · [Station example](examples/stations.geo) | `GNEAR` selects the closest key in the query frame. `LOAD` retrieves its value. |
| Fit a surface | [GFIT](docs/isa.md#local-plane-fitting) · [GRFIT](docs/isa.md#boolean-operations-and-robust-fitting) | Compare a least-squares normal with one estimated from inliers. |
| Process a cloud | [Point cloud guide](docs/point-clouds.md) · [Roof mesh](src/roof.rs) | Input formats include integer CSV, metric LAS 1.2–1.4, LAZ and local COPC. Convert coordinates to a common metric frame first. |
| Compile a filter | [Source](examples/clip.geo) · [Compiler](src/kernel.rs) · [FPGA core](rtl/README.md) | Four instructions keep points inside a box and outside a closed sphere. Adding 1 mm in Z changes the decision. |

## What the tests establish

The [Illinois study](docs/benchmark.md#geocpu-30-reconstruction) used nine USGS point cloud samples from one survey. Three were held out for the final test. Of 16,013 roof candidates in that test, **15,644** had the LAS building label. The same test contained **23,890** labelled building points.

| Measure | Result | Interpretation |
| --- | ---: | --- |
| Precision | **97.70%** | Fraction of candidates with the building label |
| Recall | **65.48%** | Fraction of labelled building points recovered |

The detector targets roofs. Class 6 can include walls. One sample accounts for 7,982 of the 8,246 misses. The [OBJ check](examples/verify_buildings.py) compares two volume calculations on the same models. Independent reference volumes and building boundaries are still needed.

The [hardware tests](rtl/README.md#verification-on-23-december-2026) matched 691 decisions across 11 programs in RTL and mapped simulation. Clock frequency, throughput and power on a physical board remain unmeasured.

[Research guide](docs/literature/README.md) · [32 references in BibTeX](docs/literature/geocpu.bib) · [Cite GeoCPU 3.0](CITATION.cff)

## Author and permissions

© 2026 [Anton (@Wanrun96)](https://github.com/Wanrun96) · [All rights reserved](LICENSE)

You may read the source, examples and documentation on GitHub. Building, running, copying, modifying, redistributing or incorporating GeoCPU into another project requires prior written permission. Rights under applicable law and the [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#d-user-generated-content), including forks on GitHub, remain in effect.

[Request permission](https://github.com/Wanrun96/GeoCPU/issues/new?title=GeoCPU%20permission%20request) with the version and intended use. Issues are public, so leave out confidential details.
