# GeoCPU 3.0

[Project](../README.md) · [Русский обзор](../README.ru.md) · [ISA](isa.md) · [Input formats](point-clouds.md) · [Results](benchmark.md#geocpu-30-reconstruction) · [FPGA](../rtl/README.md) · [License](../LICENSE)

GeoCPU runs assembly programs on a Rust virtual machine. Its host tools can stream a filter over a cloud, query the spatial index or build a triangle mesh from roof samples and surveyed ground heights. A separate compiler targets a programmable SystemVerilog predicate core.

[Examples with expected results](../examples/README.md) · [Research guide](literature/README.md) · [Citation](../CITATION.cff)

## Build and run

The commands below document the author's experiments. Building or running GeoCPU requires [permission](../LICENSE).

The examples use a Rust 1.100.0 release build. Run the following in the repository root. Cargo fetches the locked Rust dependencies once, including `laz` for decompression, `spade` for triangulation, `wide` for SIMD and `rayon` for parallel queries.

```sh
cargo fetch --locked
cargo build --release --locked --offline
cargo test --locked --offline --all-targets
cargo test --locked --offline --doc
target/release/geocpu --version
target/release/geocpu reconstruct examples/surface/cloud.csv target/gable-demo --ground examples/surface/ground.csv
```

On Windows use `target/release/geocpu.exe`. The output directory must be new and its parent must exist. Open `target/gable-demo/index.html` in a browser. Drag to orbit, scroll to zoom, select a component or compare points with the mesh. The viewer works offline. The included example has a horizontal footprint of 8 × 3 m, eaves at 8 m and a 3 m ridge at 10 m. Its volume is 24 m² multiplied by the mean height of 9 m, or **216 m³**.

## From survey to model

Provide coordinates in a common metric east, north, up frame. The CLI trusts the supplied axes and units. For CSV supply integer millimetres. For local LAS, LAZ or COPC use `--las-metres` after confirming the scale, offset and vertical datum. The ground file is always a separate XYZ CSV. The survey and ground controls must cover the same area.

```sh
target/release/geocpu reconstruct survey.copc.laz target/block --las-metres --ground controls.csv --k 16 --rms-mm 100 --gap-mm 4000
```

| Option | Meaning |
| --- | --- |
| `--ground controls.csv` | Required by reconstruction. Four nearest XY controls within 30 m supply inverse-square interpolation. Exact XY takes priority. |
| `--k 16` | Maximum neighbourhood size, 3 to 255. |
| `--rms-mm 100` | Perpendicular fit tolerance in millimetres. Also controls plane grouping. |
| `--gap-mm 4000` | Maximum horizontal mesh edge length and maximum 3D step between neighbours in a support patch. Larger values can bridge separate structures. |
| `--box-mm X0 Y0 Z0 X1 Y1 Z1` | Keep a closed region of the input cloud. Coordinates are absolute millimetres. |
| `--class N` | Optional LAS class selection. Omit for geometric evaluation against independent labels. |

### How the reconstruction works

1. [GeoRAM](../src/memory.rs) indexes distinct XYZ addresses. At 1,024 or more keys, Rayon workers share read-only views of the cloud and ground indexes. Output order follows the sorted addresses. Set `RAYON_NUM_THREADS` to choose a thread count.
2. The [adaptive estimator](../src/robust.rs) tries the least-squares fit, then a deterministic RANSAC fit constrained by the query. A consensus requires at least two thirds of the local points, at least five input neighbours and a supported query within tolerance. When the fit fails with 12 or more neighbours, the next attempt uses the nearest half rounded up. Failure falls back to the original residual. Use `surface` with `--robust` to inspect these local fits separately.
3. [Roof selection](../src/roof.rs) requires height at least 2 m and slope at most 65°. For clouds with at least twice as many distinct addresses as the requested neighbour count K, the full K-point fit defines support points at RMS up to 35 mm and slope up to 45°. The K neighbours must be connected by 3D steps within the gap limit. Each candidate needs at least four support points within 10 m in 3D. At least one of the nearest 16 within that radius must define a plane within 1.5 m of the candidate. A small example below that threshold skips that support test and caps K at six.
4. The highest accepted return at each XY enters the Delaunay triangulation. Edges longer than the configured gap, degenerate triangles and triangles steeper than 65° exclude a triangle. At least two triangles must share an edge. Contours that meet at just one point get separate vertex indices.
5. The largest projected triangles seed planar patches. Each patch grows across shared edges while vertices remain within tolerance of its seed plane. The estimator refits the patch. Where both patches have at least four vertices, the algorithm projects their shared edge onto the line of intersection. It skips parallel planes and projections farther than three tolerances from the edge. Opposing gradients distinguish ridges and valleys. The mesh retains measured roof vertices.
6. [Building extrusion](../src/building.rs) adds a reversed ground triangle below each roof triangle and a wall panel on every boundary, including holes. Volume sums each projected triangle area times the mean of its three heights above ground.

### Output files

| File | Contents |
| --- | --- |
| `index.html` | Interactive model, point overlay and per-component metrics. Very large clouds are sampled for display only. |
| `model.obj` | Closed triangle and quad shells in local metres. The header records the integer XYZ origin in millimetres. Add it back after multiplying local coordinates by 1,000. |
| `candidates.csv` | Distinct absolute XYZ in millimetres before XY collapse and triangulation. |
| `buildings.csv` | Component IDs from one, mesh counts, projected area in m² and estimated volume in m³. |
| `planes.csv` | Zero-based patch ID within a component, unit normal, slope, aspect if defined and RMS. |
| `contours.csv` | Directed footprint edges in local XY metres. |
| `seams.csv` | Pairs of adjacent patches, intersection type and local endpoints in metres. |

### Limits

The method assumes one top surface per XY and vertical walls under the roof boundary. It can merge nearby buildings, split a building into many components, leave holes or classify vegetation as roof. Overhangs and measured façades require a different model. A closed mesh establishes internal geometry consistency. The [evaluation](benchmark.md#geocpu-30-reconstruction) measures class agreement at individual points and does not establish building counts or surveying accuracy.

The `batch` path streams blocks of up to 65,536 selected points. KNN, surface fitting and reconstruction keep the selected cloud index in memory. Use `--box-mm` to select a working area with a margin for neighbours. COPC uses local file seeks. Cropping changes the candidate set and can cut a building at the edge.

## Compile a program for CPU and FPGA

[clip.geo](../examples/clip.geo) uses a box and a sphere. It inverts the sphere result and ANDs the two flags. On the example CSV it accepts zero-based rows 2 and 3. The point at exactly 5 m is excluded, while adding one millimetre in Z puts it outside the sphere.

```sh
target/release/geocpu batch examples/clip.geo examples/points.csv
target/release/geocpu compile examples/clip.geo > target/clip.hex
python rtl/check.py --gates
```

The [compiler](../src/kernel.rs) resolves constant setup once. The software path also supports standalone distances. The hardware path accepts up to 16 predicate or Boolean operations and emits one 256-bit configuration word per operation. [Hardware instructions and verification](../rtl/README.md) describe the protocol. Reconstruction, GRFIT and GeoRAM run on the host. Physical FPGA tests are pending.
