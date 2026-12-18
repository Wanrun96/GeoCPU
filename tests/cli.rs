use std::io::Write;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn run(input: &[u8], program: &str, options: &[&str]) -> Output {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("geocpu-{}-{id}.input", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(input)
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_geocpu"))
        .args(["batch", program])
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
