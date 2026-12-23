# GeoCPU performance experiments

[Overview](../README.md) · [Distance baseline](../examples/baseline.rs) · [Packed columns](../examples/throughput.rs) · [Nearest address](../examples/neighbors.rs) · [Queries after writes](#nearest-address-queries-after-writes) · [K nearest addresses](#k-nearest-addresses-on-usgs-lidar) · [Surface analysis](#surface-analysis-on-illinois-lidar) · [LAS generator](../examples/las_grid.py)

The main question is how much a coordinate instruction costs once its operands are ready. The second question is when preparing those operands pays for itself.

## GeoCPU 3.0 reconstruction

The [reconstruction command](guide-3.0.md) uses local plane fits and nearby planar support to identify roof candidates. We tested the release build on Windows x86-64 on 23 December 2026. Data came from the [Illinois USGS survey](#surface-analysis-on-illinois-lidar) using the same coordinate conversion, duplicate handling, ground controls and hidden evaluation labels as the 2.3 experiment.

The development set contains the three original EPT nodes. We chose the three neighbours one Y index lower for validation. A first version requiring only proximity to planar samples reached 94.38% precision and 93.69% recall there. False positives on vegetation motivated a further test of the distance to the supported planes. We chose the final distances on the development set, revisited validation, then tested the unchanged method on the three neighbours one Y index higher. All nine nodes come from a single survey. Only the last three were held out for the final method.

| Set | Queries | Reference class 6 | 3.0 candidates | True positives | 3.0 precision | 3.0 recall | 2.3 precision | 2.3 recall |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Development | 132,784 | 31,862 | 29,777 | 28,764 | 96.60% | 90.28% | 97.21% | 71.90% |
| Validation | 133,063 | 39,068 | 37,767 | 36,485 | 96.61% | 93.39% | 97.69% | 80.56% |
| Final holdout | 107,945 | 23,890 | 16,013 | 15,644 | 97.70% | 65.48% | 98.51% | 49.98% |

Precision divides true positives by the number of candidates. Recall divides them by the number of reference building addresses. These scores apply to distinct points before triangulation. Class 6 covers buildings, including walls, whereas the detector looks for elevated patches up to 65° from horizontal. The target of 95% precision and 90% recall was met on the first two sets. Recall fell short on the holdout.

| Holdout node | Class 6 recovered | Candidates | Closed shells |
| --- | ---: | ---: | ---: |
| 10-764-372-511 | 6,073 / 14,055 | 6,096 | 12 |
| 11-1511-748-1023 | 3,206 / 3,220 | 3,207 | 1 |
| 11-1524-708-1023 | 6,365 / 6,615 | 6,710 | 8 |

The first holdout node accounts for 7,982 of the 8,246 misses. Of these 7,982 points, 4,149 had an original 16-neighbour slope above 65° and 6,789 had RMS above 100 mm. The groups overlap. Across the three holdout nodes 325 of 369 false positives were vegetation. A separate reference for roof faces and façades would help distinguish missed roof returns from wall returns.

The [independent mesh check](../examples/verify_buildings.py) reads the exported OBJ. It checks every directed edge against its reverse and compares the total signed tetrahedron volume per file against the sum of vertical prisms. All nine files passed, covering 59 development, 87 validation and 21 holdout shells. These are connected mesh components. One real building can produce several components and adjacent buildings can merge. Ground points were sampled from existing survey labels. No independent building outlines or volumes were available.

A separate [synthetic regression](../tests/roofs.rs) found that two disconnected groups could form a plausible support plane. Requiring connectivity within the configured gap removed the spurious patch. Repeating the checks after that change left all nine nodes' scores unchanged.

### Reproduce the 3.0 evaluation

Run from the root with Python 3.10 or later. On Windows append `.exe` to the binary path. Use new output directory names on repeated runs. Downloads are hash-checked and cached. Once cached, omit `--download`.

```sh
cargo fetch --locked
cargo build --locked --offline --release
python -m pip install numpy laspy lazrs pyproj
python examples/verify_surfaces.py target/release/geocpu --download --output target/dev-data
python examples/verify_surfaces.py target/release/geocpu --download --validation --output target/val-data
python examples/verify_surfaces.py target/release/geocpu --download --holdout --output target/test-data
python examples/verify_buildings.py target/release/geocpu target/dev-data target/dev-models --time
python examples/verify_buildings.py target/release/geocpu target/val-data target/val-models
python examples/verify_buildings.py target/release/geocpu target/test-data target/test-models
python examples/verify_compression.py target/release/geocpu --download
cargo run --release --locked --offline --example throughput -- 1000003
```

The [compressed input check](../examples/verify_compression.py) compared row numbers and distances with laspy and NumPy for 64,603 selected rows across repeated crops and class filters. Inputs were two [laspy COPC fixtures](https://github.com/laspy/laspy/tree/master/tests/data), including the multi-page hierarchy, and an Illinois LAZ node. Counts include repeated selections.

### Timing and repeatability

With one warm-up and five timed runs per worker count, the first development node (43,896 points) took a median **2.3009 s with one worker** (1.9336–5.5414 s) and **1.2526 s with four** (0.8810–2.9898 s). The 1.84× ratio includes process startup, decoding, indexing, geometry and writing all seven files. Their hashes matched across all twelve runs. The measurement used the final plane support check.

The four-lane distance kernel introduced in 2.7 took 1.636 ms for 1,000,003 packed points. The direct packed Rust loop took 1.486 ms in the same seven-round run. The maximum absolute difference from the scalar ALU was 4.55 × 10⁻¹³ m. These results establish agreement and show no speed advantage for explicit SIMD in this run. [FPGA results](../rtl/README.md) cover simulation and synthesis only.

## Earlier CPU experiments

The original distance, static nearest-address and LAS experiments used Linux x86-64 on a host reporting Intel Xeon Platinum 8573C, Rust 1.85.0, LLVM 19.1.7 and the Cargo release profile with `-C target-cpu=native`. Each executable ran on one logical CPU (Linux `taskset -c 2`). Each figure is the median of seven measured passes after one warm-up. CPU frequency, cache state and other workloads were uncontrolled. The two sessions used the same deterministic workloads. Timing intervals below are observed minima and maxima.

## Ten million distances to a fixed point

The [input generator](../examples/bench/mod.rs) produces integer millimetre positions within 1 km of the center on each horizontal axis and 50 m vertically. All paths return ten million distances in metres. Allocation, generation, assembly, tracing, result comparisons and file I/O are outside the timed regions. Execution order rotates among the scalar paths and alternates between the two packed paths.

| Operation | First session, ms | Repeat, ms | Repeat min–max, ms |
| --- | ---: | ---: | ---: |
| 0.2 scalar VM, one GDIST per call | 742.253 | 738.243 | 678.502–1086.787 |
| 2.0 scalar VM, one GDIST per call | 660.433 | 656.009 | 631.716–697.940 |
| 2.0 direct checked GeoAlu | 491.567 | 503.315 | 490.625–620.302 |
| Direct Rust on Point records, local differences | 43.123 | 41.257 | 39.709–70.317 |
| Pack Point records into reusable columns | 83.865 | 117.282 | 85.454–179.285 |
| Direct Rust on prepared columns | 18.758 | 25.824 | 21.700–34.434 |
| 2.0 batch GDIST on prepared columns | 19.006 | 21.368 | 20.483–32.940 |

The scalar VM binds P1 once, updates P0, executes one already assembled instruction and reads D0 per record. The scalar ALU checks frames and takes two `hypot` calls after wide integer subtraction. The local Rust baseline assumes one known frame and safe differences in `i64`. It uses a single square root of the squared norm. The batch plan also uses one square root on local offsets and checks the frame once per block.

The two packed loops both compiled to vector instructions including `vsqrtpd` on 256-bit registers in these builds. Their ranking changed across sessions. These measurements show that a typed batch operation can approach a specialized Rust loop. They do not establish an advantage over that loop. The speedup over the interpreter combines data layout, arithmetic and dispatch changes.

Packing alone costs more than one specialized scan of the records. In the repeat session the sum of packing and one batch median is 138.650 ms. With the same block reused for six queries, the corresponding estimate is 245.490 ms against 247.542 ms for six direct record scans. This rough crossover is sensitive to noise and assumes constant per-pass cost. Measure the actual query sequence before choosing a storage layout.

For ten million entries the three `i32` columns carry 120 MB of coordinates, compared with 320 MB for `Point` records in this 64-bit build. A distance output adds 80 MB. These are payload estimates. The benchmark also holds reference and verification arrays.

The scalar VM and checked ALU agreed exactly. Both packed paths agreed element for element. The largest observed absolute difference from the checked ALU was 4.5475 × 10⁻¹³ m in both sessions. The executable checks every value with a tolerance of `1e-14 * max(1, abs(reference))` metres. The experiment measures computational agreement, independent of survey accuracy.

## Repeated nearest-address queries

A synthetic cloud contains 65,536 distinct keys, with 256 queries in the same frame. The scan implementations operate on a vector already in memory. All three returned the same address for every query in every round.

| Operation | First session, ms | Repeat, ms | Repeat min–max, ms |
| --- | ---: | ---: | ---: |
| Populate the address map | 11.447 | 11.470 | 9.926–18.079 |
| Build the k-d tree | 7.352 | 6.638 | 6.024–8.020 |
| All 256 queries on the prepared index | 0.283 | 0.284 | 0.242–1.076 |
| Scan with local i64 squared distances | 79.999 | 82.027 | 77.601–94.997 |
| Scan with full-range GeoAlu distances | 296.952 | 328.979 | 299.166–379.588 |

The sum of the repeat medians including map construction, indexing and lookups is 18.392 ms. A one-off query can be cheaper as a scan. The index is most useful when many queries share a stable set of keys. In 2.0, each new key invalidated the index for its frame. See [the update experiment](#nearest-address-queries-after-writes) for 2.1. Point distribution, ties and the frequency of writes can change the outcome. This compares a k-d tree with exhaustive scans. It does not compare competing spatial index libraries.

## End-to-end LAS filter

The [generator](../examples/las_grid.py) writes a 200,000,227-byte uncompressed LAS 1.2 file. A flat lattice has 10,000 X values and 1,000 Y values. An independent integer square-root calculation counts the lattice points inside a closed sphere of radius 5 m at the origin.

Both sessions produced **7,853,663 matches out of 10,000,000**. Median wall times were **480.146 ms** and **321.629 ms** (repeat range 311.699–470.525 ms). Each invocation includes process startup, file reads from a warmed filesystem cache, LAS decoding, conversion to millimetres, packing, predicate evaluation and summary output. Cold storage, compression and writing ten million CSV rows are outside this result. The synthetic grid measures throughput on a known input.

A separate correctness check used the 1,065 points in [laspy's simple.las fixture](https://github.com/laspy/laspy/blob/master/tests/data/simple.las) (SHA-256 `a0570ef57b685b77a6d3e3992cbdfeecdb2c3065d3780bbeaba490818258b734`). GeoCPU results were checked against laspy and NumPy for all points and per class. With a center at the mean XYZ rounded to millimetres, the 1,000 m sphere contained 236 points. A closed box from the center to the center plus 1,000 m on each axis contained 24. This small example tests decoding and row alignment. No private survey data is included.

To repeat the fixture check, install the optional Python packages `laspy` and `numpy`, download that file and run `python3 examples/verify_las.py target/release/geocpu simple.las` after building the release executable. The [check](../examples/verify_las.py) verifies the fixture hash and compares output rows and values.

## Reproduce the workloads

These shell commands assume a full Git checkout, Rust and a Linux host. Replace CPU 2 with an available CPU or omit `taskset`. Pass a smaller count as the first argument of either distance executable on a memory-constrained machine. The optional generator uses standard Python 3 and refuses to overwrite an existing file.

```sh
export RUSTFLAGS="-C target-cpu=native"
cargo build --release --locked --offline --bin geocpu --example baseline --example throughput --example neighbors
taskset -c 2 target/release/examples/baseline
taskset -c 2 target/release/examples/throughput
taskset -c 2 target/release/examples/neighbors
objdump -Cd target/release/examples/throughput | grep -E 'throughput::direct>|batch::distances>|vsqrtpd'

python3 examples/las_grid.py target/grid.las
time taskset -c 2 target/release/geocpu batch examples/radius.geo target/grid.las --las-metres --summary
```

For the LAS timings, run the last command once to warm the cache and seven more times for the median. To reproduce the scalar 0.2 result, use the same Rust flags and copy the compatible benchmark into a separate checkout.

```sh
git worktree add --detach ../geocpu-02 48d10d5f2ac345ea3ba266b230d1163cad7a2f4f
cp -R examples/baseline.rs examples/bench ../geocpu-02/examples/
(cd ../geocpu-02 && cargo build --release --locked --offline --example baseline)
taskset -c 2 ../geocpu-02/target/release/examples/baseline
```

---

## Nearest-address queries after writes

The [updates example](../examples/updates.rs) compares GeoCPU 2.0 (`77f0db4`) and 2.1 on identical operations. Each case starts with 65,536 distinct [synthetic addresses](../examples/bench/mod.rs) in one prepared frame. A group of N writes is followed by N nearest-address queries. Half the queries probe 1 mm from the corresponding insertion. The rest are independently generated. Replacing a value keeps the key set fixed.

The short run has 64 writes and 64 queries. The long run has 1,024 of each. **Mixed** times the operations through the last query. **Total** also includes a final `GeoRam::prepare` so both versions finish with one complete tree. The 2.0 tree is already up to date at that point. Generating data, loading the initial frame, preparing it and checking results are outside both timers. Timing each individual query is included in both.

### Results on one Windows machine

Windows x86-64, Intel Core i5-8500, Rust 1.100.0 (GNU target), default Cargo release flags, one thread, no CPU pinning. Every cell is a median in milliseconds over seven measured passes after one warm-up. Case order rotates between passes. The two long runs reversed the order of the version tests. Host load and clock frequency were uncontrolled.

| Writes | Repeating group | 2.0 total | 2.1 mixed | 2.1 total | Repeat 2.0 total | Repeat 2.1 total |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 64 | Replace 1, query 1 | 0.094 | 0.091 | 0.091 | 0.092 | 0.092 |
| 64 | Insert 1, query 1 | 365.000 | 0.118 | 5.863 | 428.627 | 6.250 |
| 64 | Insert 8, query 8 | 45.345 | 0.106 | 5.706 | 51.778 | 6.441 |
| 64 | Insert 64, query 64 | 5.641 | 0.100 | 5.726 | 6.013 | 5.810 |
| 1,024 | Replace 1, query 1 | 1.137 | 1.116 | 1.116 | 1.150 | 1.144 |
| 1,024 | Insert 1, query 1 | 6,297.892 | 1.998 | 7.739 | 6,088.434 | 7.839 |
| 1,024 | Insert 8, query 8 | 793.954 | 1.915 | 7.674 | 752.399 | 7.877 |
| 1,024 | Insert 64, query 64 | 97.857 | 1.728 | 7.391 | 100.206 | 7.566 |

For 1,024 alternating insertions and queries, the first run's total times ranged from 6,048 to 6,558 ms in 2.0 and 7.46 to 8.25 ms in 2.1. In 2.0 the first search after each new key rebuilt the whole tree. In 2.1 [GeoRAM](../src/memory.rs) built 16 smaller trees, including merges, and left the original tree untouched until the final preparation. The counts follow from the schedule and thresholds. That final consolidation accounts for most of the 2.1 total. Calling `prepare` after every insertion would lose this benefit.

With all 64 writes before the first query, each version pays for one full build and both totals are close. Reordering writes can change answers, so comparisons should stay within a row. Replacements also show little difference. As a read-only control, [neighbors](../examples/neighbors.rs) took 0.245 ms in 2.0 and 0.216 ms in 2.1 for 256 prepared queries on this machine. Their observed ranges overlapped.

### Query latency and buffer size

This table uses the first long run with individual insertions and queries. The latency columns pool all 7,168 measured searches, including any merges they trigger. They exclude writes and the final explicit preparation. Times are in microseconds. The last column covers the whole sequence including preparation, in milliseconds.

| Index | Builds during queries | p95, µs | p99, µs | Max, µs | Total, ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.0 | 1,024 full | 6,995.8 | 10,496.5 | 36,333.6 | 6,297.892 |
| 2.1, buffer 16 | 64 partial | 2.3 | 3.7 | 60.7 | 7.247 |
| 2.1, buffer 64 | 16 partial | 2.5 | 3.9 | 63.3 | 7.739 |
| 2.1, buffer 256 | 4 partial | 3.0 | 3.8 | 61.4 | 7.871 |

The threshold of 16 gave the lowest median total in both long runs. In the repeat, the totals were 7.414, 7.839 and 8.517 ms for thresholds of 16, 64 and 256 respectively. The default of 64 builds a quarter as many trees and limits the direct scan to 63 keys. A threshold of 256 can leave 255 keys to scan. These are engineering choices for this prototype. The largest tree can still merge during a longer stream. This test grows the address set by only 1.56%, so the measured maximum is no bound on future query latency.

Windows peak working set sampled every 40 ms was approximately 13.9 MiB for 2.0 and 14.2 MiB for 2.1 in the first long run. This process-wide measure includes the generator and reference checks and does not isolate index allocations.

### What happens when the frame doubles?

The `--grow` run starts with 1,024 keys and adds another 1,024. In the alternating case, the last query in 2.1 combines the initial tree with all new keys. The final explicit preparation then has no work left. The benchmark reports the median latency of that specific query across seven passes.

| Version | Total, ms | Repeat total, ms | Query p99, µs | Query after final insertion, µs | Repeat final query, µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.0 | 77.747 | 77.437 | 108.3 | 94.5 | 94.6 |
| 2.1 | 1.402 | 1.401 | 2.5 | 110.3 | 119.4 |

One full merge per 1,024 queries can fall outside the 99th percentile. In these runs that query took longer in 2.1 than in 2.0, even though the entire sequence was much faster. Applications with a per-query deadline should measure merges at their expected frame size.

### Reproduce and verify

Use a fresh shell with default Rust flags. The same [benchmark source](../examples/updates.rs) runs on both versions. For the threshold comparison, change only `BUFFER_LIMIT` in a separate copy of [memory.rs](../src/memory.rs). On Windows pass `target/release/geocpu.exe` to Python.

```sh
cargo run --release --locked --offline --example updates
cargo run --release --locked --offline --example updates -- --long
cargo run --release --locked --offline --example updates -- --grow
cargo run --release --locked --offline --example neighbors
cargo build --release --locked --offline --bin geocpu
python3 examples/verify_georam.py target/release/geocpu

git worktree add --detach ../geocpu-20 77f0db4
cp examples/updates.rs ../geocpu-20/examples/
(cd ../geocpu-20 && cargo run --release --locked --offline --example updates)
(cd ../geocpu-20 && cargo run --release --locked --offline --example updates -- --long)
(cd ../geocpu-20 && cargo run --release --locked --offline --example updates -- --grow)
```

Every timed address matched an exhaustive `GeoAlu::nearest` scan over the keys visible at that step. The example checks the stored values and repeats the last search after consolidation. Both Rust search paths use the same distance arithmetic. The [independent Python check](../examples/verify_georam.py) uses unbounded integers and compares 2,051 pairs of GNEAR and LOAD results in two frames, including a tie beyond 128 bits. The [research guide](literature/README.md) connects the design to prior work.

## K nearest addresses on USGS LiDAR

We used two public EPT nodes from the [2021 California survey](https://www.fisheries.noaa.gov/inport/item/73205). [USGS 3DEP LiDAR Point Clouds](https://registry.opendata.aws/usgs-lidar/) was accessed on 2026-12-23. The [project metadata](https://s3-us-west-2.amazonaws.com/usgs-lidar-public/CA_SanBern_EMRI_1_2021/ept.json) specifies EPSG:3857 for horizontal coordinates. These checks measure Euclidean distance in the supplied XYZ coordinate grid. Web Mercator distorts horizontal distances. A search in one node covers that sample only, without the other EPT levels or adjacent nodes.

| EPT node | Input rows | Unique XYZ | Class 2 rows | Unique class 2 XYZ |
| --- | ---: | ---: | ---: | ---: |
| [4-11-1-7](https://s3-us-west-2.amazonaws.com/usgs-lidar-public/CA_SanBern_EMRI_1_2021/ept-data/4-11-1-7.laz) | 59,921 | 59,917 | 40,609 | 40,608 |
| [4-13-11-7](https://s3-us-west-2.amazonaws.com/usgs-lidar-public/CA_SanBern_EMRI_1_2021/ept-data/4-13-11-7.laz) | 58,240 | 58,238 | 52,145 | 52,144 |

The [verification script](../examples/verify_knn.py) pins both LAZ files by SHA-256. It decompresses them to temporary LAS files with laspy and lazrs. The reference converts the raw centimetre steps and whole-metre offsets directly to integer millimetres. GeoCPU's LAS reader separately applies scale, offset and rounding. Each sample is tested both with all returns and with class 2 only.

For each of those four selections the script generates 64 probes, including exact keys, offset positions and a midpoint tied for first place. It exhaustively computes squared integer distances after checking that the coordinate differences fit the local bound. A stable sort by distance over unique XYZ-sorted keys resolves ties. Reference generation runs outside all timers.

- The [CLI](point-clouds.md#find-neighbours-in-a-point-cloud) matched all **15,360** ranks for K = 1, 3, 8, 16 and 32. Coordinates and ranks were exact. Distances in metres agreed to a relative tolerance of 10⁻¹⁴.
- A separate program for each selection replayed the original writes through STORE. Two GNEAR calls caused indexing before the last writes. Each `GKNN P0 P0 16` read the old P0 and filled the entire point bank. All **4,096** register values matched the reference.
- An [independent full-range check](../examples/verify_georam.py) exercises interleaved writes and queries with unbounded Python integers. All 17,374 GKNN ranks and 2,051 GNEAR/LOAD pairs matched, including a tie whose squared distance needs 130 bits.

For a concrete tie in the first node, the probe at `(-12754708290, 3997496855, 508465)` mm has neighbours at offsets `(0, -55, -15)` and `(0, 55, 15)` mm. Both have squared distance 3,250 mm². The key with the smaller Y wins for K = 1.

### Reproduce the LiDAR check

Use Python with NumPy, laspy and lazrs for the external check. Run these commands from the repository root after `cargo fetch --locked`. On Windows the binary path ends in `.exe`.

```sh
cargo build --release --locked --offline --bin geocpu
python -m pip install numpy laspy lazrs
python examples/verify_knn.py target/release/geocpu --download --time
python examples/verify_georam.py target/release/geocpu --knn
```

Omit `--download` for subsequent offline runs with the two files cached under `target/knn`. The optional `--time` runs each K = 8 command seven more times after verification and checks byte-for-byte repeatability. Timings include process startup, reading the decompressed LAS, building the map and index, 64 queries, and collecting 512 CSV records. They exclude LAZ decompression and reference calculation.

On the same Windows i5-8500 release setup as the update test, median wall time for the unfiltered first node was 151.95 ms and 172.22 ms in two runs. For the second node it was 212.52 ms and 571.33 ms. The host was under varying load. The spread makes these runs useful as correctness checks but unsuitable for estimating isolated search latency.

## Surface analysis on Illinois LiDAR

The [surface workflow](point-clouds.md#local-surface-analysis) uses local geometry and a separate set of ground controls. The goal was to check the normal calculation and measure how well a simple rule identifies elevated planar patches. All counts below refer to individual addresses. Several such addresses can belong to one building.

### Samples and controls

We accessed the [USGS 3DEP LiDAR Point Clouds](https://registry.opendata.aws/usgs-lidar/) on 2026-12-23. Three EPT nodes from [West Central Illinois, 2017](https://www.fisheries.noaa.gov/inport/item/72412) contain both class 2 (ground) and class 6 (buildings) in the Springfield area. The survey describes manual review of ground and building roof tops. Class 6 is used as a proxy for a roof return. A node is a subset of the available returns, with no neighbouring tiles or other hierarchy levels loaded.

The [script](../examples/verify_surfaces.py) checks LAZ hashes, transforms the [EPT](https://s3-us-west-2.amazonaws.com/usgs-lidar-public/USGS_LPC_IL_WestCentral_2017_LAS_2019/ept.json) horizontal coordinates from EPSG:3857 to WGS 84 / UTM zone 16N (EPSG:32616) and retains the supplied NAVD88 elevations. It rounds to integer millimetres, sorts XYZ and collapses duplicates. Conflicting labels at the same XYZ are marked 0. Of 134,163 input rows, 134,114 distinct addresses remained.

Every 32nd class 2 key in XYZ order, beginning with the first in each node, supplied a ground control. These 1,330 controls were removed from the searchable cloud and query rows. The remaining 132,784 positions went into an XYZ-only LAS and a matching CSV of queries. The command received the controls and no evaluation labels. The experiment is conditional on a ground reference from the same survey. It does not evaluate extraction of the ground model itself.

### Results with K = 16 and 100 mm RMS tolerance

| EPT node | Queries | Ground controls | Reference class 6 | Roof candidates | Candidates in class 6 | Class 6 recovered |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10-764-371-511 | 43,896 | 282 | 24,779 | 16,512 | 16,502 | 66.6% |
| 11-1511-747-1023 | 61,302 | 768 | 2,037 | 2,619 | 2,003 | 98.3% |
| 11-1524-707-1023 | 27,586 | 280 | 5,046 | 4,437 | 4,405 | 87.3% |
| Total | 132,784 | 1,330 | 31,862 | 23,568 | 22,910 | 71.9% |

Of the roof candidates, **97.2%** had class 6. The rule recovered **71.9%** of class 6 addresses. Of 8,952 missed class 6 points, 8,787 exceeded the RMS tolerance, 124 were labelled as planes and 41 lacked geometric support. Of 658 roof candidates outside class 6, 571 were marked as high vegetation. The two percentages have different denominators. Neither measures the fraction of complete roofs detected.

The terrain rule recovered 38,794 of 41,169 remaining class 2 points (94.2%). Of 78,429 terrain candidates, 38,794 had class 2 (49.5%) and 39,249 had class 1 (unclassified). Treat class 1 as unresolved when interpreting the ground results. The three selected nodes, one survey and one set of thresholds limit generalization.

### Independent checks and replay

For 32 evenly spaced query rows per node, NumPy performed an exhaustive neighbour sort, singular value decomposition of the centered XYZ offsets and a separate horizontal ground search. All 96 samples passed. The largest unit-normal difference allowing for sign was below 1.1 × 10⁻¹⁴. RMS differed by less than 3 × 10⁻¹⁶ m and ground heights agreed to 10⁻¹⁰ m. These are checks of numerical agreement. The [synthetic example](../examples/surface/cloud.csv) separately checks opposite roof slopes, a ridge and level ground.

```sh
cargo build --release --locked --offline --bin geocpu
python -m pip install numpy laspy lazrs pyproj
python examples/verify_surfaces.py target/release/geocpu --download --output target/surfaces/report
```

On Windows use `target/release/geocpu.exe`. The optional download caches the three LAZ nodes in `target/surfaces`. Omit `--download` once they are cached. Choose a new output directory for each saved run, or omit `--output` to use temporary files.

Open the generated `index.html` for an offline comparison of the predictions, source labels and class 6 disagreements. Select a point to inspect its normal, slope, residual and height. The three subdirectories contain the inputs, controls, predictions and reference labels in matching query order. The [viewer template](../examples/surface/view.html) receives data only during report generation.

## Historical 0.2 experiment on short programs

The experiment asks how much time GeoCPU spends binding positions, executing a short assembled program and reading its output, compared with calling the same Rust geometry functions directly.

```sh
cargo run --release --locked --offline --example compare
```

### Workloads

| Input | Program | Output checked |
| --- | --- | --- |
| 100,000 synthetic point pairs | GDIST | 3D distance in metres |
| 100,000 synthetic roof triangles | GNORMAL, GSLOPE, GASPECT | Plane slope and downhill azimuth in degrees |

Both paths use the same deterministic input arrays, checked GeoAlu functions and preallocated output buffers. The interpreter binds two or three points with `set_point`, runs the preassembled program with tracing disabled and reads the result registers. Generation and assembly are outside execution timings.

One full warm-up precedes 11 measured rounds on one thread. Execution order alternates. The example compares every output after each round, outside the timed region, and stops on a mismatch. A separate loop measures construction and disposal of 1,000 programs per round.

### One reference run

Linux x86-64, Intel Xeon Platinum 8573C as reported by the host, Rust 1.85.0, Cargo release profile, default compiler target settings. Times are medians per input. The ranges cover the fastest and slowest of the 11 rounds.

| Workload | Direct Rust, ns | GeoCPU, ns | Ratio of medians |
| --- | ---: | ---: | ---: |
| Distance | 38.5 (36.9–44.8) | 54.9 (50.5–62.7) | 1.43× |
| Roof slope and aspect | 141.8 (131.5–161.8) | 165.5 (155.4–204.9) | 1.17× |

Median assembly and disposal time was 157.1 ns for the distance program and 442.9 ns for the three-instruction roof program. Every measured output matched.

In this run, interpretation added 16.4 ns per point pair and 23.7 ns per triangle when comparing the medians. The relative cost was smaller for the more expensive geometry workload. Absolute timings will vary with CPU, compiler, host load and data distribution.

Because both paths call GeoAlu, their agreement tests data binding and instruction execution. The [geometry tests](../tests/geometry.rs) independently check known angles, all four aspect quadrants, reversed point order, degenerate inputs and extreme coordinate values. This experiment evaluates a CPU interpreter. It cannot predict hardware acceleration, real LiDAR throughput or the performance of a spatial index.
