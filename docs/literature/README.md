# GeoCPU 3.0 research guide

[Project](../../README.md) · [Instruction set](../isa.md) · [Benchmarks](../benchmark.md) · [32 references in BibTeX](geocpu.bib) · [Cite GeoCPU](../../CITATION.cff)

**Which part of a building reconstruction did we actually verify?** The [Illinois holdout](../benchmark.md#geocpu-30-reconstruction) tests the selection of individual points. The [OBJ check](../../examples/verify_buildings.py) tests the mesh. [Section 6](#6-from-a-roof-patch-to-a-building) shows how to assess the two results separately.

| Topic | What to inspect |
| --- | --- |
| [GeoRAM](#1-what-does-it-cost-to-add-a-point-to-georam) | Search latency immediately after a write and the cost of merging trees |
| [Types and hardware](#2-geometric-types-and-hardware-instructions) | Coordinate frames, integer precision and programmable filters |
| [Batch processing](#3-when-does-packing-coordinates-pay-off) | Time spent packing XYZ compared with time spent computing |
| [LiDAR formats](#4-checking-lidar-input) | Scale, offsets, classifications and half-millimetre rounding |
| [Surface normals](#5-from-three-points-to-a-roof-slope) | Neighbourhood size and sensitivity to noise |
| [Building geometry](#6-from-a-roof-patch-to-a-building) | Roof planes, shell validity and independent measurements |

Use the [BibTeX file](geocpu.bib) to look up authors, DOIs and source links. PDFs and local catalogues stay outside the repository. Papers describe related methods. The linked GeoCPU measurements come from this project's own tests.

## 1. What does it cost to add a point to GeoRAM?

Start with section III of [ikd-Tree](https://arxiv.org/abs/2102.10808) and figure 2 of [BDL-tree](https://arxiv.org/abs/2112.06188). Compare the update strategies with the [GeoCPU experiment](../../examples/updates.rs), which measures the 2.0 and 2.1 implementations. The baseline is [the 2.0 snapshot at `77f0db4`](https://github.com/Wanrun96/GeoCPU/tree/77f0db47869959b6221ab5bd1bb53e0fba4ccd7f).

In GeoCPU 2.0, each frame stored its values in a `BTreeMap`. The `LOAD` instruction looked up an exact address. For up to 16 keys, `GNEAR` scanned the keys directly. For larger sets, it built a k-d tree. Overwriting a value preserved the tree. Inserting a new address forced the next query to rebuild the entire tree.

[GeoRAM 2.1](../../src/memory.rs) still stores values in the map. Once the first tree exists, each frame buffers its new keys. While the buffer holds fewer than 64 keys, `GNEAR` scans them directly and searches the existing trees. At 64 keys or more, the next query builds a tree from the buffer. GeoRAM merges trees of similar sizes. The [merge and read preparation rules](../isa.md#memory-and-faults) let the largest tree survive short bursts of inserts.

Operation order matters. Suppose the only stored point is at 10 m. We query the nearest address to 4 m and then write a point at 5 m. Moving the write ahead of the query changes the answer from 10 m to 5 m. The experiment checks each result against an exhaustive scan of the keys already present at the time of the query.

| Paper | What to test in GeoCPU |
| --- | --- |
| [Cai, Xu, Zhang · ikd-Tree (2021)](https://arxiv.org/abs/2102.10808), § III.C–E | Measure the latency of occasional expensive updates when rebuilding subtrees locally. Disable downsampling to preserve every address. |
| [Yesantharao et al. · BDL-tree (2021)](https://arxiv.org/abs/2112.06188), § III.D and IV.B | The authors combine a buffer with several static trees of increasing size. Start with one tree and a list of new keys. |
| [Men et al. · Pkd-tree (2025)](https://doi.org/10.1145/3709712), § 4 and 6 | For batches of inserts, compare rebuilding affected subtrees with a full rebuild. Vary thread count and data skew separately. |
| [Michalopoulos et al. · skd-tree (2026)](https://doi.org/10.14778/3860016.3860017), § 3–4 | Each node uses several splits along one axis. Test whether shallower traversal pays off once node size and the tightness of spatial bounds are factored in. |

### What the experiment showed

Starting with 65,536 addresses, 1,024 inserts with a query after each took **6,298 ms in 2.0 and 7.74 ms in 2.1**. The totals include the final merge into one tree. In a shorter run with all 64 new addresses inserted before the first query, both versions took about 6 ms. These are medians for synthetic data on one machine. The [benchmark report](../benchmark.md#nearest-address-queries-after-writes) includes repeat runs, individual query latencies and a comparison of buffer thresholds of 16, 64 and 256 keys.

In the [station example](../../examples/stations.geo), the point at 240.5 m is equidistant from stations at 240 and 241 m. The smaller X coordinate wins. The [memory tests](../../tests/memory.rs) check that merging trees preserves this tie-break. An [independent Python check](../../examples/verify_georam.py) recomputes distances with arbitrary-precision integers and verifies both the address and the loaded value.

[Doubling the address count](../benchmark.md#what-happens-when-the-frame-doubles) from 1,024 to 2,048 took 1.40 ms in GeoCPU 2.1. The 99th percentile of query latency was 2.5 µs. Measured separately, the query that merged all the trees took a median of 110.3 µs. These rare events matter to applications with a hard latency limit. A useful next test would measure merges on a LiDAR cloud with uneven point density.

### Finding the K nearest addresses in GeoCPU 2.2

The [GKNN instruction](../isa.md#k-nearest-addresses) visits the trees and buffer in one pass. Until it has K candidates, the search keeps both branches open. The distance to the farthest candidate then sets the pruning threshold. If the lower bound for the second branch equals that threshold, the search must still visit it. The branch may contain a key with a smaller X, Y or Z coordinate.

The [USGS experiment](../benchmark.md#k-nearest-addresses-on-usgs-lidar) covered two survey samples and included separate runs on class 2 points. All 15,360 result ranks and 4,096 register values matched an exhaustive search. The neighbours are exact within each selected sample. A query near a tile edge must also consider other nodes whose bounds could contain a closer point.

### Foundations and alternative data structures

| Paper | Connection to the code |
| --- | --- |
| [Bentley · Multidimensional Binary Search Trees (1975)](https://doi.org/10.1145/361002.361007) | GeoCPU's `partition` function chooses the axis with the largest spread and splits the points at the median. |
| [Friedman, Bentley, Finkel · Best Matches (1977)](https://doi.org/10.1145/355744.355745) | In `visit`, a branch remains eligible when its lower bound equals the best distance so far. It could hold a lexicographically smaller address. |
| [Museth · VDB (2013)](https://doi.org/10.1145/2487228.2487235) | Compare a sparse integer grid with `LOAD` and `STORE` on dense patches and sparse data. Account for the cost of retaining exact coordinates within each block. |
| [Laso, Yermo · Cheesemap (2026 journal edition)](https://doi.org/10.1016/j.future.2025.108060) | Compare dense and sparse voxel indexes for roofs, vertical façades and clouds with uneven point density. Retain every key within each voxel. |

## 2. Geometric types and hardware instructions

A position tagged with a coordinate frame can serve as both an operand and a memory address in GeoCPU. The [assembler](../../src/program.rs) checks register types. The [ALU](../../src/alu.rs) checks frame compatibility at run time. When comparing designs, evaluate these guarantees separately from execution cost.

| Paper | Ideas to test |
| --- | --- |
| [Geisler et al. · Gator (2020)](https://doi.org/10.1145/3428241), § 3–4 | A type records the object kind, reference frame and representation. Try detecting incompatible frames in constants at assembly time while keeping run-time checks for input data. |
| [Han et al. · PointISA (MICRO 2025)](https://doi.org/10.1145/3725843.3756122) | The [MICRO program](https://www.microarch.org/micro58/program/) lists PointISA as an instruction set extension for point cloud analytics. For a meaningful comparison with GeoCPU, fix the task, numeric precision, input size and required outputs first. |
| [Becker et al. · K-D Bonsai (ISCA 2023)](https://arxiv.org/abs/2302.00361) | The design detects precision loss during compression and recomputes affected results. GeoCPU's local `i32` offsets are exact when they fit in the block. For new formats, measure how often computation falls back to full precision and count errors at the sphere boundary. |
| [Becker et al. · Caravan (ISCA 2025)](https://doi.org/10.1145/3695053.3731075), § 3 | Nearby queries often follow similar branches. On a fixed frame, compare spatially grouped queries with a random permutation. Include the time to group the queries and restore the original result order. |
| [Heinzle et al. · A Hardware Processing Unit for Point Sets (2008)](https://doi.org/10.2312/EGGH/EGGH08/021-031) | The authors separate neighbour search from local processing on an FPGA. The [GeoCPU filter](../../rtl/README.md) implements `GWITHIN` and `GINSIDE`. On hardware, measure transfer time, stalls and accepted results per second separately. |
| [Müller, Teubner, Alonso · Glacier (2010)](https://doi.org/10.1145/1807167.1807307) | Glacier compiles streaming queries into hardware circuits. GeoCPU's [compiler](../../src/kernel.rs) emits up to 16 configuration words for a fixed [spatial core](../../rtl/geo_core.sv). Compare setup time and the cost per accepted point across different stream lengths. |

## 3. When does packing coordinates pay off?

[BatchPlan](../../src/batch.rs) handles one operation on X, Y and Z columns. The [3.0 kernel](../../src/kernel.rs) can combine several predicates and Boolean operations. Both resolve constant inputs before processing points. In the [ten-million-point experiment](../benchmark.md#ten-million-distances-to-a-fixed-point), packing the data cost more than a single direct pass over the records. For repeated queries, the number of times a block can be reused matters.

| Paper | Experiment |
| --- | --- |
| [Boncz, Zukowski, Nes · MonetDB/X100 (2005)](https://www.cidrdb.org/cidr2005/papers/P19.pdf) | Compare blocks of 1,024 to 65,536 points with 1, 2, 4, 8 and 16 queries. Measure packing time, processing time and total time including input. |
| [Kersten et al. · Compiled and Vectorized Queries (2018)](https://doi.org/10.14778/3275366.3275370) | For points that must lie inside both a box and a sphere, compare combining two precomputed masks with evaluating both predicates in one pass. Check every row and vary the fraction of points that pass the first filter. |

## 4. Checking LiDAR input

The [reader](../../src/input.rs) accepts LAS 1.2–1.4, LAZ and local COPC files whose coordinates are in metres after applying scale and offset. The [CLI](../point-clouds.md) assigns the program's frame tag to the data. Check the units, axis order and vertical datum before running the program. Matching frame tags establish only that the identifiers agree.

| Source | What to check |
| --- | --- |
| [ASPRS · LAS 1.4 R16 (2025)](https://github.com/ASPRSorg/LAS/releases/tag/1.4.R16) | Check point counts, scale, offset and classification against the header and record tables. Formats 0–5 use five bits for the class code. Formats 6–10 use a separate byte. Verify that filtering preserves source row numbers. |
| [ASPRS · LAS 1.5 R00 (2025)](https://github.com/ASPRSorg/LAS/releases/tag/1.5.R00) | Before adding support, review the new header, the removal of formats 0–5 and the WKT description of the coordinate system. The current reader should explicitly reject version 1.5. |
| [Isenburg · LASzip (2013)](https://doi.org/10.14358/PERS.79.2.209) | Test lossless LAZ decoding by comparing raw integer XYZ values and classes before conversion to millimetres. Then compare the final mask. |
| [Bell, Butler, Manning · COPC 1.0 (2021)](https://copc.io/) | The octree hierarchy supports selective reads of LAZ data. Exact searches must consider both data-bearing internal nodes and leaves. Compare the original record numbers with [the compressed input check](../../examples/verify_compression.py) after cropping. |
| [Schütz, Ohrhallinger, Wimmer · Fast Out-of-Core Octree Generation (2020)](https://doi.org/10.1111/cgf.14134) | Split large point clouds into chunks that fit in memory. Keep every point when validating exact queries because downsampling for display changes the results. |
| [Butler et al. · PDAL (2021)](https://doi.org/10.1016/j.cageo.2020.104680) | Use [filters.crop](https://pdal.org/en/stable/stages/filters.crop.html) as an independent check for a 3D box. Compare the selected points, including duplicate counts, then measure the entire path from file to result. |
| [PROJ · Geocentric to Topocentric Conversion](https://proj.org/en/stable/operations/conversions/topocentric.html) | For geographic input, set a local origin and convert through geocentric coordinates to east, north and up. Use control points to check axis directions. |
| [PostGIS · ST_3DDWithin](https://postgis.net/docs/ST_3DDWithin.html) | Check `GWITHIN` on pairs of 3D points with the same units on all axes. At the boundary, also compute the sum of squares with integers to distinguish rounding effects from instruction errors. |

**A half-millimetre test.** A sample LAS 1.2 file used an X scale of 0.0005 m, zero offset, Y = Z = 0 and raw X values of `[-3, -1, 0, 1, 3]`. For a sphere of radius zero at the origin, GeoCPU returned the mask `[0, 0, 1, 0, 0]`. Using [`numpy.rint`](https://numpy.org/doc/stable/reference/generated/numpy.rint.html) produced `[0, 1, 1, 1, 0]`. At an exact halfway point, Rust's [`f64::round`](https://doc.rust-lang.org/std/primitive.f64.html#method.round) rounds away from zero and NumPy rounds to even. The [verification script](../../examples/verify_las.py) targets a single file. When adapting it to other surveys, make the rounding rule explicit.

## 5. From three points to a roof slope

In GeoCPU 2.3, [GFIT](../isa.md#local-plane-fitting) selects the K nearest addresses and estimates the plane normal from the eigenvector associated with the smallest eigenvalue of the scatter matrix. The [Point Cloud Library tutorial](https://pointclouds.org/documentation/tutorials/normal_estimation.html) explains how neighbourhood size affects estimates near surface boundaries. [GPLANAR](../../examples/fit.geo) compares the root mean square distance to the plane with a specified tolerance.

In the [Illinois survey](../benchmark.md#surface-analysis-on-illinois-lidar), 8,787 of the 8,952 missed building points had a fit residual above 100 mm. The [3.0 experiments](../benchmark.md#geocpu-30-reconstruction) test smaller neighbourhoods, robust fitting and local plane support. The final evaluation includes the number of false positives on vegetation.

In [roof.geo](../../examples/roof.geo), three points define a plane with a slope of 26.565051° and a downslope azimuth of 90°. For measured data, the first step is to identify which points belong to the same roof face.

| Paper | What to test |
| --- | --- |
| [Shewchuk · Robust Geometric Predicates (1997)](https://www.cs.cmu.edu/~quake/robust.html) | Test the correctness of a geometric predicate's sign separately from the estimate's sensitivity to noise. Moving one of three nearly collinear points by a millimetre can change the normal's direction substantially. |
| [Fischler, Bolles · RANSAC (1981)](https://doi.org/10.1145/358669.358692) | Fit candidate planes to triples of points, skip degenerate triples and count the points within tolerance. Refit the plane to the inliers. |
| [Huang et al. · City3D (2022)](https://doi.org/10.3390/rs14092254) | For a building with several roof faces, evaluate point segmentation and the geometry of each face separately. The LAS building class includes both walls and roofs. |
| [Schnabel, Wahl, Klein · Efficient RANSAC (2007)](https://doi.org/10.1111/j.1467-8659.2007.01016.x) | The paper detects multiple primitive types in a point cloud. GeoCPU's [local estimator](../../src/robust.rs) targets a plane. Vary the fraction of wall and roof points near a ridge, then compare the retained inliers and normal. |

The [test cloud](../../examples/surface/cloud.csv) contains two planes sharing a ridge and a separate patch of ground. Add controlled noise, outliers and wall points. Measure slope error, the fraction of correctly assigned points and the shortest angular distance between azimuths. For 359° and 1°, that distance is 2°. Test horizontal and vertical planes separately because [`GASPECT`](../isa.md#geometry-and-precision) is undefined for both.

## 6. From a roof patch to a building

A point can pass a local plane test and still belong to a tree or a neighbouring building. The 3.0 [reconstruction procedure](../guide-3.0.md#how-the-reconstruction-works) adds a support test on larger clouds, triangulates the highest accepted sample at each XY and extrudes the roof to the estimated ground.

| Question | Reference | What GeoCPU checks |
| --- | --- | --- |
| Did the detector select building returns? | [USGS 3DEP LiDAR Point Clouds](https://registry.opendata.aws/usgs-lidar/) | The [Illinois evaluation](../benchmark.md#geocpu-30-reconstruction) compares distinct XYZ candidates with LAS class 6 **before** triangulation. Labels identify buildings, including walls. Ground controls come from the same survey. |
| Do the roof planes meet correctly? | [Nan and Wonka · PolyFit (2017)](https://doi.org/10.1109/ICCV.2017.258) | PolyFit selects faces from intersecting planes. The [GeoCPU mesh](../../src/roof.rs) retains measured roof vertices and computes seams between patches. The [gable test](../../tests/roofs.rs) checks the position and length of one ridge. |
| Is the exported shell valid? | [Ledoux · val3dity (2018)](https://doi.org/10.1186/s40965-018-0043-x) | The [OBJ check](../../examples/verify_buildings.py) pairs each edge with its reverse and compares a signed tetrahedron volume sum with the [prism calculation](../../src/building.rs). Self-intersections and other geometric validity conditions need separate tests. |

### A result you can check by hand

The [synthetic cloud](../../examples/surface/cloud.csv) has two rows of roof points 3 m apart. Across either row, heights in metres are 8, 9, 10, 9 and 8 at 2 m intervals. The cross-section encloses an 8 × 8 m rectangle plus a triangle with base 8 m and height 2 m. The cross-sectional area is 72 m². Multiplying by the 3 m ridge length gives **216 m³**.

For a real survey, match components to independently measured footprints before comparing volumes. Report merged and split buildings separately. The [current holdout](../benchmark.md#geocpu-30-reconstruction) has no independent reference volumes.
