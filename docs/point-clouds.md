# Processing a point cloud

[GeoCPU](../README.md) · [Batch instruction rules](isa.md#compiling-a-batch) · [Rust kernels](../src/batch.rs) · [Reader](../src/input.rs)

Choose a Cartesian frame and check that all three axes and the vertical reference agree with the program. The CLI assigns the program's frame to the file. The frame ID is a caller-defined label. The reader performs no CRS detection, reprojection or height conversion.

## Run the six-point example

Run `cargo fetch --locked` once before the offline examples. See the [3.0 guide](guide-3.0.md) for reconstruction and OBJ export.

```sh
cargo run --release --locked --offline -- batch examples/radius.geo examples/points.csv
```

The CSV header must be `x_mm,y_mm,z_mm`. Each subsequent row holds exactly three signed integers. The units are millimetres. There is no quoting, empty field or decimal syntax. The command writes the following CSV to standard output.

```csv
row,match
0,1
1,1
2,0
3,0
4,0
5,1
```

The second record, (3000, 4000, 0), lies exactly on the 5 m sphere. Adding one millimetre of height puts the third record outside. Use [window.geo](../examples/window.geo) to test a closed box or [distance.geo](../examples/distance.geo) to obtain the `distance_m` column.

## Select building points in a local survey

Suppose a survey uses metre coordinates. A query centered on (100, 200, 15) m with a radius of 8 m is written as follows. Replace these illustrative coordinates with a location in the survey and save the program as `site.geo`.

```asm
POINT P1 1 100000 200000 15000
RADIUS R0 8000
GWITHIN F0 P0 P1 R0
```

For a file where class 6 denotes buildings, run this command.

```sh
cargo run --release --locked --offline -- batch site.geo survey.las --las-metres --class 6 --summary
```

The explicit `--las-metres` flag confirms that XYZ is in metres after applying the LAS scale and offset. The reader supports LAS 1.2–1.4, LAZ and local [COPC 1.0](https://copc.io/) files. The Rust [laz decoder](https://crates.io/crates/laz) handles compressed records. A compressed 1.4 file can mirror a nonzero extended count in the legacy field. A conflicting count fails. The reader uses XYZ and the classification code, ignores other attributes and keeps flagged records when their class matches. Formats 0–5 have five class bits. Formats 6–10 use an entire byte. Omit `--class` to process every point.

Use `--box-mm X0 Y0 Z0 X1 Y1 Z1` to select an inclusive box in any cloud. In [COPC](../src/input/copc.rs) the reader traverses hierarchy pages, includes internal nodes, checks each chunk against the LAZ table and seeks past disjoint chunks. The final test uses rounded integer millimetres. The implementation retains the hierarchy and chunk table in memory. A CSV, LAS or ordinary LAZ crop scans the input. All row IDs refer to physical input order. A crop restricts the searchable cloud for KNN and fits, so include extra space near tile boundaries if neighbours outside the region matter.

The reader computes `round((raw * scale + offset) * 1000)` in binary64 and rejects nonfinite or out-of-range results. Rounding is to the nearest millimetre, with exact halves away from zero. Submillimetre detail and precision near floating-point limits may be lost. Supply integer CSV when exact original millimetres are required.

## Interpret results

With `--summary`, the CLI reports the total raw rows and the number processed after class filtering. It then reports matches for predicates or the minimum and maximum distances for a nonempty distance result. Without that option, the CLI emits one result per selected record in input order. The zero-based `row` refers to the original input, so it remains valid after class selection. Use the mask to join results back to the input point cloud.

The CLI streams blocks of at most 65,536 selected points. Each block starts at its first point and can end early if any axis would overflow a signed 32-bit local offset. Coordinate storage stays bounded as the number of records grows. A malformed record can abort processing after earlier blocks have been written. Check the process exit status before using redirected output.

## Find neighbours in a point cloud

The first file contains the searchable addresses. The second file contains one query per row, always in integer millimetres with the same `x_mm,y_mm,z_mm` header. The last argument is a positive integer K. Both files must use the same Cartesian frame.

```sh
cargo run --release --locked --offline -- knn examples/points.csv examples/queries.csv 3
cargo run --release --locked --offline -- knn survey.las queries.csv 8 --las-metres --class 2
```

For the first query in [queries.csv](../examples/queries.csv), the three closest keys in [points.csv](../examples/points.csv) are as follows.

```csv
query,rank,x_mm,y_mm,z_mm,distance_m
0,1,0,0,0,0
0,2,0,0,-2000,2
0,3,3000,4000,0,5
```

- `query` is the zero-based query row. `rank` starts at 1 for each query. XYZ identifies the address. Distances are displayed in metres. The order uses exact integer squared distances followed by X, Y and Z, even if the printed distances round to the same value.
- LAS filtering happens before indexing. Repeated coordinates, including duplicates after rounding to millimetres, form one address. A query equal to a stored address returns it first. To search only for other points, request one extra result and remove the exact match if present.
- The CLI returns up to K distinct keys per query. It reports an error for an empty cloud or empty class selection. An empty query file with a valid header produces only the output header. Check the process exit code before using redirected output.
- `knn` keeps the selected unique addresses and their index in RAM. Queries stream through that index. Memory grows with the cloud and the requested result count. The block size limit for `batch` does not apply. Both tools use the same LAS and LAZ decoder.

The [LiDAR check](benchmark.md#k-nearest-addresses-on-usgs-lidar) exercises the command and the separate [GKNN instruction](isa.md#k-nearest-addresses) on real returns.

## Local surface analysis

The default fit retains 2.3 semantics. Add `--robust` with K between 3 and 255 to try a consensus fit and smaller neighbourhoods. This command reports individual local fits. For context filtering and mesh generation use [reconstruct](guide-3.0.md).

```sh
cargo run --release --locked --offline -- surface examples/surface/cloud.csv examples/surface/queries.csv 6 --ground examples/surface/ground.csv
cargo run --release --locked --offline -- surface survey.las queries.csv 16 --las-metres --ground controls.csv --rms-mm 100
```

The cloud and query files follow the [knn conventions](#find-neighbours-in-a-point-cloud). Use a local metric frame with Z up. Provide the same CSV for both inputs to analyse each row of that cloud. A LAS cloud can be filtered with `--class N`. Filtering takes place before neighbour selection. Each query requires K distinct keys, with K at least three. Insufficient points cause an error. A degenerate fit produces a row with blank measurements and the label `degenerate` so later queries can continue.

The CSV columns give the zero-based query row, unit normal XYZ, perpendicular RMS in metres, slope and downhill aspect in degrees, height of the query above ground in metres and the local label. Horizontal and vertical surfaces have a blank aspect. A missing ground estimate leaves the height blank. Positive normal Z means up. See the [fit specification](isa.md#local-plane-fitting).

### When a patch gets a label

The optional `--ground` file contains independent ground controls in the same `x_mm,y_mm,z_mm` CSV format. [GroundModel](../src/ground.rs) searches in XY, using the last height supplied for each XY pair. An exact XY match takes priority. Otherwise it interpolates the ground using inverse squared horizontal distances to the nearest four controls within 30 m. It works with fewer controls when necessary. Without a local control the classifier makes no roof or terrain decision.

For each identifiable normal the following rules apply in order. The RMS tolerance defaults to 100 mm. Adjust it with `--rms-mm N`.

| Label | First applicable condition |
| --- | --- |
| `rough` | Neighbourhood RMS exceeds the tolerance. |
| `unsupported` | The query lies outside the sphere centred on the fitted centroid through the farthest sample, or its plane distance exceeds twice the tolerance. |
| `terrain_candidate` | Absolute height above ground is at most 0.30 m and slope is at most 45°. |
| `roof_candidate` | Height above ground is at least 2 m and slope is at most 65°. |
| `plane` | All other supported planar fits, including those without a ground reference. |

The rules describe individual neighbourhoods. They do not reconstruct connected buildings or guarantee a land-cover class. Neighbourhoods spanning two roof faces can be rough. Flat vegetation or a raised platform can resemble a roof. Sparse ground controls, outliers, mixed vertical references and missing returns at tile boundaries can bias the labels. See the [labelled data experiment](benchmark.md#surface-analysis-on-illinois-lidar).

## Use a prepared block from Rust

```rust
use geocpu::{BatchPlan, Point, PointBlock, Program};

fn main() -> Result<(), String> {
    let center = Point { frame: 1, mm: [0; 3] };
    let mut block = PointBlock::new(center);
    block.push(Point { frame: 1, mm: [3000, 4000, 0] })?;
    let program = Program::assemble("POINT P1 1 0 0 0\nRADIUS R0 5000\nGWITHIN F0 P0 P1 R0")?;
    let plan = BatchPlan::compile(&program)?;
    let mut matches = vec![0; block.len()];
    plan.mask_into(&block, &mut matches)?;
    assert_eq!(matches, [1]);
    Ok(())
}
```

Reuse the block across queries. `distances_into` and `mask_into` reuse compatible output buffers. `BatchPlan::run` allocates the result and returns a typed `BatchOutput`.
