use geocpu::{Degrees, GeoAlu as G, Point, Vector};

fn p(mm: [i64; 3]) -> Point {
    Point { frame: 7, mm }
}
fn v(mm: [i64; 3]) -> Vector {
    Vector { frame: 7, mm }
}
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
}

#[test]
fn midpoint_has_symmetric_rounding_and_no_sum_overflow() {
    let (lo, hi) = (i64::MIN, i64::MAX);
    for (a, b, expect) in [
        ([0, 0, 0], [1, -1, 2], [1, -1, 1]),
        ([lo, hi, lo], [lo, hi, hi], [lo, hi, -1]),
        ([-3, 3, 1], [-2, 2, 2], [-3, 3, 2]),
    ] {
        assert_eq!(G::midpoint(p(a), p(b)).unwrap(), p(expect));
        assert_eq!(G::midpoint(p(b), p(a)).unwrap(), p(expect));
    }
}

#[test]
fn cross_product_is_exact_even_at_integer_limits() {
    let (lo, hi) = (i64::MIN, i64::MAX);
    let cross = G::cross(v([lo, hi, 0]), v([lo, lo, 0])).unwrap();
    assert_eq!(cross.mm2, [0, 0, i128::MAX - (1i128 << 63) + 1]);
    let reversed = G::cross(v([lo, lo, 0]), v([lo, hi, 0])).unwrap();
    assert_eq!(reversed.mm2[2], -cross.mm2[2]);
    assert_eq!(G::normal(cross).unwrap().xyz(), [0.0, 0.0, 1.0]);
}

#[test]
fn angles_distinguish_parallel_opposite_and_zero_vectors() {
    let a = v([3, 4, 0]);
    for (b, angle) in [([6, 8, 0], 0.0), ([-3, -4, 0], 180.0), ([-4, 3, 0], 90.0)] {
        close(G::angle(a, v(b)).unwrap().0, angle);
    }
    assert!(G::angle(a, v([0; 3])).is_err());
    let huge = v([i64::MIN; 3]);
    close(G::angle(huge, huge).unwrap().0, 0.0);
    let adjacent = G::angle(v([i64::MAX, 1, 0]), v([i64::MAX, 2, 0])).unwrap();
    assert!(adjacent.0 > 0.0 && adjacent.0 < 1e-15);
}

#[test]
fn all_azimuth_quadrants_and_both_windings() {
    // z = east*x + north*y. Its downhill gradient is (-east,-north).
    // E,N,U origin has large offsets, while edge runs are only 1 mm.
    let origin = p([i64::MAX - 100, i64::MIN + 100, 5000]);
    for east in -12..=12 {
        for north in -12..=12 {
            let b = G::translate(origin, v([1, 0, east])).unwrap();
            let c = G::translate(origin, v([0, 1, north])).unwrap();
            let rise = ((east * east + north * north) as f64).sqrt();
            for normal in [
                G::plane(origin, b, c).unwrap(),
                G::plane(origin, c, b).unwrap(),
            ] {
                close(G::slope(normal).0, rise.atan().to_degrees());
                if rise == 0.0 {
                    assert!(G::aspect(normal).is_err());
                } else {
                    let az = G::aspect(normal).unwrap().0;
                    assert!((0.0..360.0).contains(&az));
                    close(az.to_radians().sin(), -east as f64 / rise);
                    close(az.to_radians().cos(), -north as f64 / rise);
                }
            }
        }
    }
}

#[test]
fn horizontal_vertical_and_degenerate_cases_are_distinct() {
    let a = p([0; 3]);
    let b = p([1, 0, 0]);
    let c = p([0, 0, 1]);
    assert!(G::plane(a, b, p([2, 0, 0])).is_err());
    assert!(G::plane(a, a, c).is_err());
    let wall = G::plane(a, b, c).unwrap();
    close(G::slope(wall).0, 90.0);
    assert!(G::aspect(wall).is_err());
    close(G::inclination(a, c).unwrap().0, 90.0);
    close(G::inclination(c, a).unwrap().0, -90.0);
    close(G::inclination(a, b).unwrap().0, 0.0);
    assert!(G::inclination(b, b).is_err());
}

#[test]
fn rotations_preserve_exact_axis_turns_and_round_general_results() {
    let input = v([1000, 0, 0]);
    let z = v([0, 0, 7]);
    for angle in [90.0, 450.0, -270.0] {
        assert_eq!(
            G::rotate(input, z, Degrees(angle)).unwrap(),
            v([0, 1000, 0])
        );
    }
    assert_eq!(
        G::rotate(input, v([0, 0, -1]), Degrees(90.0)).unwrap(),
        v([0, -1000, 0])
    );
    assert_eq!(
        G::rotate(input, z, Degrees(45.0)).unwrap(),
        v([707, 707, 0])
    );
    assert_eq!(
        G::rotate(input, v([1, 1, 1]), Degrees(120.0)).unwrap(),
        v([0, 1000, 0])
    );
    assert_eq!(
        G::rotate(input, v([0, 1, 0]), Degrees(90.0)).unwrap(),
        v([0, 0, -1000])
    );
    assert_eq!(
        G::rotate(v([0, 1, 0]), input, Degrees(90.0)).unwrap(),
        v([0, 0, 1])
    );
    assert!(G::rotate(input, z, Degrees(f64::NAN)).is_err());
    assert!(G::rotate(input, v([0; 3]), Degrees(0.0)).is_err());
}

#[test]
fn rotations_report_overflow_instead_of_saturating() {
    let z = v([0, 0, 1]);
    let x = v([i64::MIN, 0, 0]);
    assert_eq!(G::rotate(x, z, Degrees(90.0)).unwrap(), v([0, i64::MIN, 0]));
    assert!(G::rotate(x, z, Degrees(-90.0)).is_err());
    assert!(G::rotate(v([i64::MAX, i64::MAX, 0]), z, Degrees(45.0)).is_err());
    assert_eq!(
        G::rotate(v([i64::MAX, 0, 0]), z, Degrees(90.0)).unwrap(),
        v([0, i64::MAX, 0])
    );
}

#[test]
fn nearest_uses_all_130_bits_and_ignores_other_frames() {
    let (lo, hi) = (i64::MIN, i64::MAX);
    let far = p([hi; 3]);
    let near = p([hi, lo, lo]);
    let other = Point {
        frame: 8,
        mm: [lo; 3],
    };
    assert_eq!(G::nearest(p([lo; 3]), [far, other, near]).unwrap(), near);
    assert!(G::nearest(p([lo; 3]), [other]).is_err());
    // Gap of one squared millimetre. Floating-point distance would tie,
    // incorrectly favouring the lexicographically smaller, farther address.
    let a = p([lo, 0, 0]);
    let b = p([lo, -1, 0]);
    assert_eq!(G::nearest(p([hi, 0, 0]), [b, a]).unwrap(), a);
    assert_eq!(
        G::nearest(p([0; 3]), [p([0, 1, 0]), p([0, -1, 0])]).unwrap(),
        p([0, -1, 0])
    );
}

#[test]
fn bounds_include_all_faces_and_zero_width_axes() {
    let b = G::bounds(p([8, 2, 7]), p([-1, 6, 7])).unwrap();
    assert_eq!(b.min_mm, [-1, 2, 7]);
    assert_eq!(b.max_mm, [8, 6, 7]);
    for x in -2..=9 {
        for y in 1..=7 {
            for z in 6..=8 {
                assert_eq!(
                    G::inside(p([x, y, z]), b).unwrap(),
                    (-1..=8).contains(&x) && (2..=6).contains(&y) && z == 7
                );
            }
        }
    }
}
