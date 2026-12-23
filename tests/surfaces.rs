use geocpu::{
    BatchPlan, Cpu, GeoAlu, GeoRam, GroundModel, Metres, Point, Program, Radius, SurfaceClass,
};

fn p(x: i64, y: i64, z: i64) -> Point {
    Point {
        frame: 4,
        mm: [x, y, z],
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-11, "{a} vs {b}");
}

#[test]
fn tilted_plane_is_translation_and_order_invariant() {
    for base in [0, i64::MAX - 100, i64::MIN + 100] {
        let mut points = [(2, 3), (0, 0), (1, 1), (12, 3), (-3, -7), (0, 8)]
            .map(|(x, y)| p(base + x, base + y, base - 2 * x + 3 * y));
        for _ in 0..2 {
            let fit = GeoAlu::fit_plane(&points).unwrap().unwrap();
            assert_eq!(fit.normal.frame(), 4);
            for (a, b) in fit.normal.xyz().into_iter().zip([2.0, -3.0, 1.0]) {
                close(a, b / 14.0_f64.sqrt());
            }
            assert_eq!(fit.rms, Metres(0.0));
            close(
                fit.distance(p(base + 2, base - 3, base + 1)).unwrap().0,
                14.0_f64.sqrt() / 1000.0,
            );
            points.reverse();
        }
    }
}

#[test]
fn flat_and_vertical_fits_have_canonical_normals_and_no_aspect() {
    let (a, b) = (i64::MIN, i64::MAX);
    let horizontal = [p(a, a, 10), p(b, a, 10), p(a, b, 10), p(b, b, 10)];
    let vertical = [p(10, 0, 0), p(10, 0, 500), p(10, 400, 0)];
    let wall = [p(0, 0, 0), p(100, 0, 20), p(0, 0, 35)];
    for (points, expected) in [
        (&horizontal[..], [0., 0., 1.]),
        (&vertical[..], [1., 0., 0.]),
        (&wall[..], [0., 1., 0.]),
    ] {
        let fit = GeoAlu::fit_plane(points).unwrap().unwrap();
        assert_eq!(fit.normal.xyz(), expected);
        assert!(GeoAlu::aspect(fit.normal).is_err());
    }
}

#[test]
fn lines_coincident_points_and_isotropic_samples_have_no_preferred_plane() {
    let q = p(0, 0, 0);
    assert!(GeoAlu::fit_plane(&[q, q]).is_err());
    assert_eq!(GeoAlu::fit_plane(&[q; 5]).unwrap(), None);
    let line = (1..=64).map(|i| p(i, 2 * i, -5 * i)).collect::<Vec<_>>();
    assert_eq!(GeoAlu::fit_plane(&line).unwrap(), None);
    let ball = [
        p(1, 0, 0),
        p(-1, 0, 0),
        p(0, 1, 0),
        p(0, -1, 0),
        p(0, 0, 1),
        p(0, 0, -1),
    ];
    assert_eq!(GeoAlu::fit_plane(&ball).unwrap(), None);
    let other = Point { frame: 5, ..q };
    assert!(GeoAlu::fit_plane(&[q, q, other]).is_err());
    let fit = GeoAlu::fit_plane(&[q, ball[0], ball[2]]).unwrap().unwrap();
    assert!(fit.distance(other).is_err());
}

#[test]
fn rms_is_an_orthogonal_population_distance_in_metres() {
    let points = [
        p(-1000, -1000, 50),
        p(1000, -1000, -50),
        p(1000, 1000, 50),
        p(-1000, 1000, -50),
    ];
    let fit = GeoAlu::fit_plane(&points).unwrap().unwrap();
    assert_eq!(fit.normal.xyz(), [0., 0., 1.]);
    assert_eq!(fit.rms, Metres(0.05));
    assert!(GeoAlu::planar(fit.rms, Radius(50)));
    assert!(!GeoAlu::planar(fit.rms, Radius(49)));
    assert_eq!(
        fit.classify(points[0], None, Radius(49)).unwrap(),
        SurfaceClass::Rough
    );
}

#[test]
fn nearest_fit_includes_new_keys_but_never_their_values() {
    let mut ram = GeoRam::default();
    let q = p(0, 0, 0);
    for x in 0..256 {
        ram.store(p(x, 0, 0), p(1, 2, 3)).unwrap();
    }
    assert!(ram.fit_plane(q, 2).is_err());
    assert!(ram.fit_plane(q, 257).is_err());
    assert_eq!(ram.fit_plane(q, 3).unwrap(), None);
    for y in 1..=65 {
        ram.store(p(0, y, 0), p(0, y, 90)).unwrap();
        let fit = ram.fit_plane(q, 3).unwrap().unwrap();
        assert_eq!(fit.normal.xyz(), [0., 0., 1.]);
    }
    ram.prepare(4).unwrap();
    assert_eq!(ram.fit_plane(q, 256).unwrap().unwrap().rms, Metres(0.0));
}

#[test]
fn ground_uses_xy_distance_and_a_closed_support_radius() {
    let mut ground = GroundModel::default();
    let q = p(0, 0, 5000);
    ground.store(p(-1000, 0, 0)).unwrap();
    ground.store(p(2000, 0, 5000)).unwrap();
    assert_eq!(ground.height_above(q, Radius(999)).unwrap(), None);
    close(
        ground.height_above(q, Radius(1000)).unwrap().unwrap().0,
        5.0,
    );
    close(
        ground.height_above(q, Radius(2000)).unwrap().unwrap().0,
        4.0,
    );
    ground.store(p(0, 0, 1)).unwrap();
    ground.store(p(0, 0, 6000)).unwrap();
    assert_eq!(
        ground.height_above(q, Radius(0)).unwrap(),
        Some(Metres(-1.0))
    );
    assert!(ground
        .height_above(Point { frame: 8, ..q }, Radius(0))
        .is_err());
    ground.store(p(1, 2, i64::MAX - 5)).unwrap();
    assert_eq!(
        ground.height_above(p(1, 2, i64::MAX), Radius(0)).unwrap(),
        Some(Metres(0.005))
    );
}

#[test]
fn a_plane_alone_cannot_identify_a_roof() {
    let q = p(0, 0, 0);
    let flat = GeoAlu::fit_plane(&[p(-1000, -1000, 0), p(1000, -1000, 0), p(0, 2000, 0)])
        .unwrap()
        .unwrap();
    let classify = |point, height| flat.classify(point, height, Radius(100)).unwrap();
    assert_eq!(classify(q, None), SurfaceClass::Plane);
    assert_eq!(
        classify(q, Some(Metres(0.30))),
        SurfaceClass::TerrainCandidate
    );
    assert_eq!(classify(q, Some(Metres(1.99))), SurfaceClass::Plane);
    assert_eq!(classify(q, Some(Metres(2.0))), SurfaceClass::RoofCandidate);
    assert_eq!(
        classify(p(0, 0, 201), Some(Metres(2.0))),
        SurfaceClass::Unsupported
    );
    assert_eq!(
        classify(p(5000, 0, 0), Some(Metres(2.0))),
        SurfaceClass::Unsupported
    );
    let wall = GeoAlu::fit_plane(&[q, p(0, 1, 0), p(0, 0, 1)])
        .unwrap()
        .unwrap();
    assert_eq!(
        wall.classify(q, Some(Metres(10.0)), Radius(100)).unwrap(),
        SurfaceClass::Plane
    );
}

#[test]
fn fit_encoding_packs_two_destinations_and_accepts_a_full_byte_count() {
    let program = Program::assemble("GFIT N13 D14 P15 255\nGPLANAR F15 D14 R13").unwrap();
    assert_eq!(program.words(), [[0x1b, 0xed, 15, 255], [0x1c, 15, 14, 13]]);
    assert!(BatchPlan::compile(&program).is_err());
    for bad in [
        "GFIT N0 D1 P0 2",
        "GFIT N0 D1 P0 256",
        "GFIT P1 D0 P0 4",
        "GFIT N1 R0 P0 4",
        "GFIT N1 D0 V0 4",
        "GFIT N0 D0 P0",
        "GPLANAR F0 N0 R0",
        "GPLANAR F0 D1 A0",
    ] {
        assert!(Program::assemble(bad).is_err(), "{bad}");
    }
}

#[test]
fn fit_writes_both_banks_at_once_and_traps_without_clobbering_either() {
    let mut cpu = Cpu::default();
    let q = p(0, 0, 0);
    cpu.set_point(2, q).unwrap();
    for key in [q, p(1, 0, 0), p(0, 1, 0)] {
        cpu.memory_mut().store(key, key).unwrap();
    }
    let program = Program::assemble("GFIT N13 D14 P2 3\nRADIUS R1 0\nGPLANAR F9 D14 R1").unwrap();
    let mut trace = Vec::new();
    cpu.run(&program, |_, _, line| trace.push(line.to_owned()))
        .unwrap();
    assert!(trace[0].contains("N13 = F4") && trace[0].contains(" | D14 = 0.000000000 m"));
    assert_eq!(cpu.flag(9), Some(true));
    let before = (cpu.normal(13), cpu.distance(14));
    let other = Point { frame: 7, ..q };
    cpu.set_point(2, other).unwrap();
    for i in 0..3 {
        let key = Point {
            mm: [i, 0, 0],
            ..other
        };
        cpu.memory_mut().store(key, key).unwrap();
    }
    for k in [3, 4] {
        let bad = Program::assemble(&format!("GFIT N13 D14 P2 {k}")).unwrap();
        assert!(cpu.run(&bad, |_, _, _| panic!("fault was traced")).is_err());
        assert_eq!((cpu.normal(13), cpu.distance(14)), before);
        assert_eq!(cpu.pc(), 0);
    }
}

#[test]
fn example_fits_an_east_facing_roof() {
    let mut cpu = Cpu::default();
    cpu.run_quiet(&Program::assemble(include_str!("../examples/fit.geo")).unwrap())
        .unwrap();
    assert_eq!(cpu.flag(0), Some(true));
    close(cpu.angle(0).unwrap().0, 26.56505117707799);
    close(cpu.angle(1).unwrap().0, 90.);
}
