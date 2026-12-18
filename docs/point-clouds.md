# Processing a point cloud

[GeoCPU](../README.md) · [Batch instruction rules](isa.md#compiling-a-batch) · [Rust kernels](../src/batch.rs) · [Reader](../src/input.rs)

Choose a Cartesian frame and check that all three axes and the vertical reference agree with the program. The CLI assigns the program's frame to the file. The frame ID is a caller-defined label. The reader performs no CRS detection, reprojection or height conversion.

## Run the six-point example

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

The explicit `--las-metres` flag confirms that XYZ is in metres after applying the LAS scale and offset. The reader supports uncompressed LAS 1.2–1.4 with valid point formats for the file version. Decompress LAZ first. The reader uses XYZ and the classification code, ignores other attributes and keeps flagged records when their class matches. Formats 0–5 have five class bits. Formats 6–10 use an entire byte. Omit `--class` to process every point.

The reader computes `round((raw * scale + offset) * 1000)` in binary64 and rejects nonfinite or out-of-range results. Rounding is to the nearest millimetre, with exact halves away from zero. Submillimetre detail and precision near floating-point limits may be lost. Supply integer CSV when exact original millimetres are required.

## Interpret results

With `--summary`, the CLI reports the total raw rows and the number processed after class filtering. It then reports matches for predicates or the minimum and maximum distances for a nonempty distance result. Without that option, the CLI emits one result per selected record in input order. The zero-based `row` refers to the original input, so it remains valid after class selection. Use the mask to join results back to the input point cloud.

The CLI streams blocks of at most 65,536 selected points. Each block starts at its first point and can end early if any axis would overflow a signed 32-bit local offset. Coordinate storage stays bounded as the number of records grows. A malformed record can abort processing after earlier blocks have been written. Check the process exit status before using redirected output.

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
