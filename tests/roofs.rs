use geocpu::{GeoAlu, GroundModel, Point, Radius, RoofOptions, SeamKind, Survey};

fn p(x: i64, y: i64, z: i64) -> Point {
    Point {
        frame: 5,
        mm: [x, y, z],
    }
}
fn gable(x0: i64) -> Vec<Point> {
    [0, 3000]
        .into_iter()
        .flat_map(|y| (-2i64..=2).map(move |x| p(x0 + 2000 * x, y, 10000 - x.abs() * 1000)))
        .collect()
}
fn ground() -> GroundModel {
    let mut model = GroundModel::default();
    for x in [-5000, 12000] {
        for y in [0, 3000] {
            model.store(p(x, y, 0)).unwrap();
        }
    }
    model
}
#[test]
fn separates_gable_and_finds_intersection() {
    let mut points = gable(0);
    points.extend([p(0, 0, 10000), p(6000, 0, 0), p(8000, 3000, 0)]);
    let s = Survey::reconstruct(&points, &mut ground(), RoofOptions::default()).unwrap();
    assert_eq!(s.candidates.len(), 10, "{s:?}");
    assert_eq!(s.roofs.len(), 1);
    let r = &s.roofs[0];
    assert_eq!(r.triangles.len(), 8);
    assert_eq!(r.planes.len(), 2);
    assert_eq!(r.seams.len(), 1);
    let b = r.building(p(0, 0, 0)).unwrap();
    assert_eq!(b.footprint_m2, 24.);
    assert_eq!(b.volume_m3, 216.);
    assert_eq!(b.walls.len(), 10);
    let mut edges = std::collections::BTreeSet::new();
    for face in b
        .roof
        .iter()
        .chain(&b.base)
        .map(|t| t.as_slice())
        .chain(b.walls.iter().map(|w| w.as_slice()))
    {
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            assert!(edges.insert((a, b)));
        }
    }
    assert!(edges.iter().all(|&(i, j)| edges.contains(&(j, i))));
    assert_eq!(r.seams[0].kind, SeamKind::Ridge);
    let origin = r.vertices[0].point.mm;
    for [x, _, z] in r.seams[0].ends {
        assert!((x + origin[0] as f64).abs() < 1e-8);
        assert!((z + origin[2] as f64 - 10000.).abs() < 1e-8);
    }
    assert_eq!((r.seams[0].ends[1][1] - r.seams[0].ends[0][1]).abs(), 3000.);
}
#[test]
fn robust_fit_rejects_outliers_and_preserves_input_indices() {
    let mut cloud = vec![];
    for x in 0..5 {
        for y in 0..4 {
            cloud.push(p(
                i64::MAX - 1000 + x * 100,
                100 * y,
                500 - 50 * x + ((x + y) % 3),
            ));
        }
    }
    cloud.extend([p(i64::MAX - 800, 200, 1200), p(i64::MAX - 900, 200, 50)]);
    let fit = GeoAlu::ransac(&cloud, Radius(5)).unwrap().unwrap();
    assert_eq!(fit.inliers, (0..20).collect::<Vec<_>>());
    assert!((GeoAlu::slope(fit.plane.normal).0 - 26.565).abs() < 0.1);
    assert_eq!(fit, GeoAlu::ransac(&cloud, Radius(5)).unwrap().unwrap());
    assert!(GeoAlu::ransac(&cloud[..2], Radius(1)).is_err());
    cloud[1].frame = 0;
    assert!(GeoAlu::ransac(&cloud, Radius(10)).is_err());
    assert!(
        GeoAlu::ransac(&[p(0, 0, 0), p(1, 1, 1), p(2, 2, 2)], Radius(0))
            .unwrap()
            .is_none()
    );
}
#[test]
fn unsupported_ground_and_no_bridging_across_gaps() {
    let mut points = gable(0);
    points.extend(gable(15000));
    let s = Survey::reconstruct(&points, &mut ground(), RoofOptions::default()).unwrap();
    assert_eq!(s.roofs.len(), 2);
    let s = Survey::reconstruct(&gable(50000), &mut ground(), RoofOptions::default()).unwrap();
    assert!(s.roofs.is_empty());
    assert!(Survey::reconstruct(
        &points,
        &mut ground(),
        RoofOptions {
            k: 1,
            ..Default::default()
        }
    )
    .is_err());
}

#[test]
fn shared_survey_fit_is_repeatable_and_keeps_parallel_planes_separate() {
    // Two fully sampled decks and one floating six-point patch. The patch
    // is in range of the support points but 3 m from both fitted planes.
    let mut points = Vec::new();
    for x in 0..32 {
        for y in 0..32 {
            points.push(p(x * 250, y * 250, 5000));
            points.push(p(15000 + x * 250, y * 250, 5000));
        }
    }
    for x in 0..3 {
        for y in 0..2 {
            points.push(p(11000 + x * 100, 2000 + y * 100, 8000));
        }
    }
    let run = |n, cloud: &[Point]| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        pool.install(|| Survey::reconstruct(cloud, &mut ground(), RoofOptions::default()).unwrap())
    };
    let a = run(1, &points);
    points.reverse();
    let b = run(3, &points);
    assert_eq!(a.candidates.len(), 2048);
    assert_eq!(a.roofs.len(), 2);
    assert!(a == b, "survey results depend on workers or input order");
}
