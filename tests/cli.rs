use std::io::Write;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn run(input: &[u8], program: &str, options: &[&str]) -> Output {
    run_with_input(input, &["batch", program], options)
}

fn run_with_input(input: &[u8], prefix: &[&str], options: &[&str]) -> Output {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("geocpu-{}-{id}.input", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(input)
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_geocpu"))
        .args(prefix)
        .arg(&path)
        .args(options)
        .output()
        .unwrap();
    std::fs::remove_file(path).unwrap();
    output
}

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const RADIUS: &str = "examples/radius.geo";
const DISTANCE: &str = "examples/distance.geo";

#[test]
fn closed_crop_preserves_row_ids_for_csv_and_rejects_bad_boxes() {
    let data = include_bytes!("../examples/points.csv");
    let flags = ["--box-mm", "3000", "4000", "0", "3000", "4000", "1"];
    let csv = b"x_mm,y_mm,z_mm\n-2,0,0\n3000,4000,0\n3000,4000,1\n3000,4000,2\n";
    assert_eq!(ok(run(csv, RADIUS, &flags)), "row,match\n1,1\n2,0\n");
    assert!(
        !run(data, RADIUS, &["--box-mm", "1", "1", "1", "0", "2", "2"])
            .status
            .success()
    );
    assert!(!run(data, RADIUS, &flags[..6]).status.success());
}

#[test]
fn laz_stream_decodes_chunks_and_class_before_filtering() {
    use laz::{LasZipCompressor, LazItemRecordBuilder, LazVlr, LazVlrBuilder};
    use std::io::Cursor;
    let raw = las(2, 1);
    let items = LazItemRecordBuilder::default_for_point_format_id(1, 72 - 28).unwrap();
    let vlr = LazVlrBuilder::new(items).with_fixed_chunk_size(1).build();
    let mut record = Vec::new();
    vlr.write_to(&mut record).unwrap();
    let mut header = raw[..227].to_vec();
    let start = 227 + 54 + record.len();
    header[96..100].copy_from_slice(&(start as u32).to_le_bytes());
    header[100] = 1;
    header[104] |= 0x80;
    let mut desc = [0u8; 54];
    desc[2..2 + LazVlr::USER_ID.len()].copy_from_slice(LazVlr::USER_ID.as_bytes());
    desc[18..20].copy_from_slice(&LazVlr::RECORD_ID.to_le_bytes());
    desc[20..22].copy_from_slice(&(record.len() as u16).to_le_bytes());
    header.extend(desc);
    header.extend(record);
    let mut out = Cursor::new(header);
    out.set_position(start as u64);
    let mut zip = LasZipCompressor::new(&mut out, vlr).unwrap();
    zip.compress_many(&raw[239..]).unwrap();
    zip.done().unwrap();
    drop(zip);
    let data = out.into_inner();
    for opts in [&["--las-metres"][..], &["--las-metres", "--class", "2"]] {
        assert_eq!(ok(run(&data, RADIUS, opts)), ok(run(&raw, RADIUS, opts)));
    }
    assert!(!run(&data[..start + 3], RADIUS, &["--las-metres"])
        .status
        .success());
}
const PATCHES: &str = "examples/surface/queries.csv";
const GROUND: &str = "examples/surface/ground.csv";

#[test]
fn reconstruction_writes_complete_reports_once_and_refuses_existing_paths() {
    let output = std::env::temp_dir().join(format!(
        "geocpu-model-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_geocpu"))
            .args(["reconstruct", "examples/surface/cloud.csv"])
            .arg(&output)
            .args(["--ground", GROUND])
            .output()
            .unwrap()
    };
    assert!(ok(run()).contains("points=16 candidates=10 components=1"));
    let read = |name: &str| std::fs::read_to_string(output.join(name)).unwrap();
    let model = read("model.obj");
    assert_eq!(model.lines().filter(|s| s.starts_with("f ")).count(), 26);
    assert!(read("buildings.csv").contains("24.000000,216.000000"));
    assert!(read("seams.csv").contains("Ridge"));
    assert_eq!(read("planes.csv").lines().count(), 3);
    assert_eq!(read("contours.csv").lines().count(), 11);
    assert_eq!(read("candidates.csv").lines().count(), 11);
    let page = read("index.html");
    assert!(page.contains("const origin") && !page.contains("/*SURVEY*/"));
    assert!(!run().status.success());
    assert_eq!(read("model.obj"), model);
    for file in [
        "model.obj",
        "buildings.csv",
        "seams.csv",
        "planes.csv",
        "contours.csv",
        "candidates.csv",
        "index.html",
    ] {
        std::fs::remove_file(output.join(file)).unwrap();
    }
    std::fs::remove_dir(output).unwrap();
}

#[test]
fn surface_separates_roof_faces_ridge_and_ground() {
    let data = include_bytes!("../examples/surface/cloud.csv");
    let out = ok(run_with_input(
        data,
        &["surface"],
        &[PATCHES, "6", "--ground", GROUND],
    ));
    let rows = out
        .lines()
        .skip(1)
        .map(|row| row.split(',').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.len() == 9));
    assert_eq!(&rows[0][6..], ["270", "9", "roof_candidate"]);
    assert_eq!(&rows[1][6..], ["90", "9", "roof_candidate"]);
    assert_eq!(rows[2][8], "rough");
    assert_eq!(&rows[3][6..], ["", "0", "terrain_candidate"]);
    let no_ground = ok(run_with_input(
        data,
        &["surface"],
        &[PATCHES, "6", "--rms-mm", "0"],
    ));
    assert_eq!(
        no_ground.lines().filter(|s| s.ends_with(",,plane")).count(),
        3
    );
}

#[test]
fn surface_keeps_degenerate_rows_and_rejects_bad_options() {
    let line = b"x_mm,y_mm,z_mm\n0,0,0\n1,0,0\n2,0,0\n";
    let out = ok(run_with_input(line, &["surface"], &[QUERIES, "3"]));
    assert_eq!(
        out.lines().skip(1).collect::<Vec<_>>(),
        ["0,,,,,,,,degenerate", "1,,,,,,,,degenerate"]
    );
    for args in [
        &[PATCHES, "2"][..],
        &[PATCHES, "4"],
        &[PATCHES, "3", "--ground"],
        &[PATCHES, "3", "--ground", "demo.geo"],
        &[PATCHES, "3", "--rms-mm", "-1"],
        &[PATCHES, "3", "--summary"],
        &[PATCHES, "3", "--class", "6"],
    ] {
        assert!(
            !run_with_input(line, &["surface"], args).status.success(),
            "{args:?}"
        );
    }
    assert!(
        !run_with_input(line, &["knn"], &[PATCHES, "2", "--ground", GROUND])
            .status
            .success()
    );
}

#[test]
fn csv_boundary_distance_rebase_and_empty_output() {
    let csv = include_bytes!("../examples/points.csv");
    assert_eq!(
        ok(run(csv, RADIUS, &[])),
        "row,match\n0,1\n1,1\n2,0\n3,0\n4,0\n5,1\n"
    );
    assert_eq!(
        ok(run(csv, RADIUS, &["--summary"])),
        "rows=6 processed=6\nmatches=3\n"
    );
    let far = b"x_mm,y_mm,z_mm\r\n0,0,0\r\n3000000000,0,0\r\n-3000000000,0,0\r\n";
    assert_eq!(
        ok(run(far, DISTANCE, &[])),
        "row,distance_m\n0,0\n1,3000000\n2,3000000\n"
    );
    assert_eq!(
        ok(run(far, DISTANCE, &["--summary"])),
        "rows=3 processed=3\nmin_m=0 max_m=3000000\n"
    );
    assert_eq!(
        ok(run(b"x_mm,y_mm,z_mm\n", DISTANCE, &["--summary"])),
        "rows=0 processed=0\n"
    );
}

#[test]
fn csv_full_block_and_tail() {
    let data = format!(
        "x_mm,y_mm,z_mm\n{}5001,0,0\n",
        "3000,4000,0\n".repeat(65536)
    );
    assert_eq!(
        ok(run(data.as_bytes(), RADIUS, &["--summary"])),
        "rows=65537 processed=65537\nmatches=65536\n"
    );
}

#[test]
fn rejects_bad_csv_flags_and_programs() {
    for s in [
        "x,y,z\n1,2,3\n",
        "x_mm,y_mm,z_mm\n1,2.0,3",
        "x_mm,y_mm,z_mm\n1,2,3,4",
        "x_mm,y_mm,z_mm\n1,2",
    ] {
        assert!(!run(s.as_bytes(), RADIUS, &[]).status.success());
    }
    for flags in [
        &["--class", "6"][..],
        &["--unknown"],
        &["--las-metres", "--class", "256"],
    ] {
        assert!(!run(b"", RADIUS, flags).status.success());
    }
    assert!(!run(b"x_mm,y_mm,z_mm\n", "examples/walk.geo", &[])
        .status
        .success());
}

// Generate two points with nonzero offsets, a negative Y, an extra record
// attribute, a gap before the points and an independent classification byte.
fn las(minor: u8, format: u8) -> Vec<u8> {
    let h: u16 = match minor {
        2 => 227,
        3 => 235,
        _ => 375,
    };
    let start = h as usize + 12;
    let len = 72usize;
    let mut data = vec![0; start + len * 2];
    data[..4].copy_from_slice(b"LASF");
    data[24] = 1;
    data[25] = minor;
    data[94..96].copy_from_slice(&h.to_le_bytes());
    data[96..100].copy_from_slice(&(start as u32).to_le_bytes());
    data[104] = format;
    data[105..107].copy_from_slice(&(len as u16).to_le_bytes());
    if minor < 4 {
        data[107] = 2;
    } else {
        data[247] = 2;
    }
    for i in 0..3 {
        data[131 + 8 * i..139 + 8 * i].copy_from_slice(&0.01_f64.to_le_bytes());
    }
    data[155..163].copy_from_slice(&1.0_f64.to_le_bytes());
    for j in 0..2 {
        let at = start + j * len;
        data[at..at + 4].copy_from_slice(&(200_i32 + j as i32).to_le_bytes());
        data[at + 4..at + 8].copy_from_slice(&(-400_i32).to_le_bytes());
        if format < 6 {
            data[at + 15] = [0xe6, 2][j];
        } else {
            data[at + 16] = [6, 201][j];
        }
    }
    data
}

#[test]
fn las_versions_offsets_scales_class_bits_and_source_indices() {
    for (minor, formats) in [(2, 0..=3), (3, 4..=5), (4, 6..=10)] {
        for format in formats {
            let data = las(minor, format);
            assert_eq!(
                ok(run(&data, RADIUS, &["--las-metres"])),
                "row,match\n0,1\n1,0\n"
            );
            let code = if format < 6 { "2" } else { "201" };
            assert_eq!(
                ok(run(&data, RADIUS, &["--las-metres", "--class", code])),
                "row,match\n1,0\n"
            );
            assert_eq!(
                ok(run(
                    &data,
                    DISTANCE,
                    &["--las-metres", "--class", "6", "--summary"]
                )),
                "rows=2 processed=1\nmin_m=5 max_m=5\n"
            );
        }
    }
}

#[test]
fn las_rejects_bad_counts_compression_sizes_scales_and_truncation() {
    let data = las(4, 6);
    for n in [0, 226, 374, data.len() - 1] {
        assert!(!run(&data[..n], RADIUS, &["--las-metres"]).status.success());
    }
    for (pos, value) in [
        (0, 0),
        (25, 1),
        (94, 0),
        (96, 0),
        (104, 0x86),
        (104, 11),
        (105, 10),
        (107, 1),
        (247, 3),
    ] {
        let mut d = data.clone();
        d[pos] = value;
        assert!(
            !run(&d, RADIUS, &["--las-metres"]).status.success(),
            "{pos}"
        );
    }
    for (pos, value) in [
        (131, 0.0),
        (139, f64::NAN),
        (147, -1.0),
        (155, f64::INFINITY),
        (163, 1e30),
    ] {
        let mut d = data.clone();
        d[pos..pos + 8].copy_from_slice(&value.to_le_bytes());
        assert!(!run(&d, RADIUS, &["--las-metres"]).status.success());
    }
}

#[cfg(unix)]
#[test]
fn closing_the_output_pipe_is_a_normal_exit() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    for args in [
        &["examples/roof.geo"][..],
        &["batch", "examples/radius.geo", "examples/points.csv"],
        &["knn", "examples/points.csv", "examples/queries.csv", "3"],
    ] {
        let (writer, reader) = UnixStream::pair().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_geocpu"))
            .args(args)
            .stdout(OwnedFd::from(writer))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
    }
}

const QUERIES: &str = "examples/queries.csv";
const KNN_HEADER: &str = "query,rank,x_mm,y_mm,z_mm,distance_m\n";

#[test]
fn knn_reuses_the_cloud_and_ranks_distinct_xyz_per_query() {
    let csv = b"x_mm,y_mm,z_mm\n3000,4000,0\n3000,4000,1\n3000,4000,0\n";
    let out = ok(run_with_input(csv, &["knn"], &[QUERIES, "999"]));
    let rows = out
        .strip_prefix(KNN_HEADER)
        .unwrap()
        .lines()
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0], "0,1,3000,4000,0,5");
    assert!(rows[1].starts_with("0,2,3000,4000,1,"));
    assert_eq!(rows[2], "1,1,3000,4000,1,0");
    assert_eq!(rows[3], "1,2,3000,4000,0,0.001");
}

#[test]
fn knn_filters_las_before_search_and_rejects_empty_selections() {
    let data = las(4, 6);
    let params = [QUERIES, "3", "--las-metres", "--class", "6"];
    let result = ok(run_with_input(&data, &["knn"], &params));
    assert!(result.starts_with(&format!("{KNN_HEADER}0,1,3000,-4000,0,5\n")));
    assert_eq!(result.lines().count(), 3);
    let empty = run_with_input(
        &data,
        &["knn"],
        &[QUERIES, "3", "--las-metres", "--class", "1"],
    );
    assert!(!empty.status.success());
    assert!(empty.stdout.is_empty());
    assert!(String::from_utf8_lossy(&empty.stderr).contains("no stored address"));
}

#[test]
fn knn_rejects_invalid_counts_flags_and_queries() {
    let csv = include_bytes!("../examples/points.csv");
    for args in [
        &[QUERIES, "0"][..],
        &[QUERIES, "-1"],
        &[QUERIES, "3.5"],
        &[QUERIES, "2", "--summary"],
        &[QUERIES, "3", "--class", "6"],
        &[QUERIES, "1", "--las-metres"],
        &["examples/knn.geo", "2"],
    ] {
        assert!(
            !run_with_input(csv, &["knn"], args).status.success(),
            "{args:?}"
        );
    }
}
