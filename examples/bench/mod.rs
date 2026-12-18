use geocpu::Point;
use std::hint::black_box;
use std::time::Instant;

pub const CENTER: Point = Point {
    frame: 1,
    mm: [-576_000_000, -1_280_000_000, 150_000],
};
pub const ROUNDS: usize = 7;

pub fn count() -> usize {
    let n = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(10_000_000);
    assert!(n > 0);
    println!(
        "GeoCPU {} | {n} distances | {ROUNDS} measured rounds after warm-up | one thread",
        env!("CARGO_PKG_VERSION")
    );
    n
}

pub fn points(n: usize) -> Vec<Point> {
    let mut state = 0x1234_5678u32;
    let mut offset = |span| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        i64::from(state >> 8) % span - span / 2
    };
    (0..n)
        .map(|_| Point {
            frame: CENTER.frame,
            mm: [
                CENTER.mm[0] + offset(2_000_001),
                CENTER.mm[1] + offset(2_000_001),
                CENTER.mm[2] + offset(100_001),
            ],
        })
        .collect()
}

pub fn timed<T>(out: &mut [T], f: impl FnOnce(&mut [T])) -> f64 {
    let start = Instant::now();
    f(black_box(out));
    black_box(out);
    start.elapsed().as_secs_f64() * 1000.0
}

pub fn report(label: &str, values: &mut [f64]) {
    values.sort_by(f64::total_cmp);
    println!(
        "{label}: {:.3} ms (range {:.3}..{:.3})",
        values[values.len() / 2],
        values[0],
        values[values.len() - 1]
    );
}

pub fn verify(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    let mut max_error = 0.0_f64;
    for (&a, &b) in actual.iter().zip(expected) {
        let err = (a - b).abs();
        assert!(err <= 1e-14 * b.abs().max(1.0));
        max_error = max_error.max(err);
    }
    println!("max absolute error vs GeoAlu: {max_error:.4e} m");
}
