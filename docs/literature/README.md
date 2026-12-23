# GeoCPU reading guide

[Project](../../README.md) · [Version map](../README.md) · [32 references in BibTeX](geocpu.bib) · [Detailed research notes for 3.0](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/literature/README.md)

Pick a question, read the paper and compare it with a specific GeoCPU example. The references include research papers, technical standards, documentation and the survey data. They describe related work and possible comparisons. Each GeoCPU measurement links to its own experiment.

## How can a point be a type and an address?

[Geisler et al., *Geometry Types for Graphics Programming* (2020)](https://doi.org/10.1145/3428241) distinguish geometric objects and reference frames. Compare the [GeoCPU register banks](../isa.md#coordinates-and-registers) with that approach. In `GMOVE P3 P2 V0` the assembler can check that `V0` is a displacement. It takes the actual register contents to check that the displacement and point share a frame.

## Why search both sides of a split?

Read [Bentley (1975)](https://doi.org/10.1145/361002.361007) for k-d trees, then [Friedman, Bentley and Finkel (1977)](https://doi.org/10.1145/355744.355745) for nearest-neighbour search. In [four stations](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/knn.geo), two keys are exactly 3 m from the query. If the second branch can tie, pruning it can change which address wins. The [GeoRAM tests](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/tests/knn.rs) check ordering and overlapping registers.

For writes between queries, compare [ikd-Tree](https://arxiv.org/abs/2102.10808) and [BDL-tree](https://arxiv.org/abs/2112.06188) with [GeoCPU's update measurements](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#nearest-address-queries-after-writes). Include the cost of the last index rebuild when comparing totals.

## Why does a ridge look rough?

The [PCL normal estimation tutorial](https://pointclouds.org/documentation/tutorials/normal_estimation.html) explains why neighbourhood size matters. At a ridge, even noise-free points can span two planes. Compare [least squares](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/surface.rs) and [consensus fitting](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/robust.rs) with the original [RANSAC paper](https://doi.org/10.1145/358669.358692) and [Schnabel, Wahl and Klein (2007)](https://doi.org/10.1111/j.1467-8659.2007.01016.x). The [example cloud](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/surface/cloud.csv) lets you inspect the coordinates directly.

## What makes a building model credible?

[PolyFit](https://doi.org/10.1109/ICCV.2017.258) selects polygonal faces from intersecting planes. [City3D](https://doi.org/10.3390/rs14092254) studies building reconstruction from airborne LiDAR. Compare both with [GeoCPU's roof triangulation and extrusion](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/guide-3.0.md#how-the-reconstruction-works).

[Ledoux's val3dity paper](https://doi.org/10.1186/s40965-018-0043-x) provides a framework for geometric validity. GeoCPU's [OBJ checker](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/verify_buildings.py) pairs directed edges and checks volume by a second calculation. A separate survey would be needed to establish how closely that volume matches a real building.

## Which part belongs on an FPGA?

[Glacier](https://doi.org/10.1145/1807167.1807307) compiles streaming queries into circuits. GeoCPU loads filter instructions into a fixed [SystemVerilog core](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/rtl/README.md). Trace the [four operations in the box-and-sphere filter](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/examples/clip.geo) through the [compiler](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/src/kernel.rs). In both approaches it matters how often the query changes and how many points arrive between changes.

## Which data were used?

The [USGS 3DEP collection](https://registry.opendata.aws/usgs-lidar/) supplies two different experiments. The [California samples](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#k-nearest-addresses-on-usgs-lidar) test neighbour order in the input grid. The [Illinois samples](https://github.com/Wanrun96/GeoCPU/blob/feat/geocpu-3.0/docs/benchmark.md#geocpu-30-reconstruction) test roof candidates against class 6 after horizontal reprojection. [LAS 1.4](https://github.com/ASPRSorg/LAS/releases/tag/1.4.R16) defines the point records and [COPC](https://copc.io/) describes spatial organisation for compressed data.

## Citing an experiment

Use [CITATION.cff](../../CITATION.cff) for GeoCPU and [geocpu.bib](geocpu.bib) for the papers and data. Include a link to the exact code revision, the dataset and the measurements you discuss. For example, the [3.0 evaluation at `aedbaa6`](https://github.com/Wanrun96/GeoCPU/blob/aedbaa68624cea4e411863b8a75f580eb0e3454e/docs/benchmark.md#geocpu-30-reconstruction) reports point-level precision and recall on three distinct splits of one survey.
