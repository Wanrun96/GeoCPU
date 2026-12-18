//! Repeated point queries. Timings separate loading, building and query costs.
use geocpu::{GeoAlu, GeoRam, Point};
use std::hint::black_box;
use std::time::Instant;

fn time<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let value = black_box(f());
    (value, start.elapsed().as_secs_f64() * 1000.0)
}

fn main() {
    const KEYS: usize = 65_536;
    const QUERIES: usize = 256;
    const ROUNDS: usize = 7;
    // Distinct X values in a shuffled 3D cloud, within the i64 scan's domain.
    let mut state = 1u32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        i64::from(state >> 12)
    };
    let keys: Vec<_> = (0..KEYS)
        .map(|i| Point {
            frame: 1,
            mm: [((i * 40503) % KEYS * 16) as i64, rand(), rand() / 10],
        })
        .collect();
    let qs: Vec<_> = (0..QUERIES)
        .map(|_| Point {
            frame: 1,
            mm: [rand(), rand(), rand() / 10],
        })
        .collect();
    let mut times = [[0.0; ROUNDS]; 5];
    let mut answers = vec![keys[0]; QUERIES];
    let mut nearest = answers.clone();
    let mut local = answers.clone();
    for round in 0..=ROUNDS {
        let (mut ram, load) = time(|| {
            let mut ram = GeoRam::default();
            for &p in black_box(&keys) {
                ram.store(p, p).unwrap();
            }
            ram
        });
        let (_, build) = time(|| ram.prepare(1).unwrap());
        let (_, query) = time(|| {
            for (&q, out) in black_box(&qs).iter().zip(&mut nearest) {
                *out = ram.nearest(q).unwrap();
            }
            black_box(&nearest);
        });
        let (_, scan) = time(|| {
            for (&q, out) in black_box(&qs).iter().zip(&mut answers) {
                *out = GeoAlu::nearest(q, keys.iter().copied()).unwrap();
            }
            black_box(&answers);
        });
        let (_, specialized) = time(|| {
            for (&q, out) in black_box(&qs).iter().zip(&mut local) {
                *out = *keys
                    .iter()
                    .min_by_key(|p| {
                        let [x, y, z] = std::array::from_fn(|j| p.mm[j] - q.mm[j]);
                        (x * x + y * y + z * z, p.mm)
                    })
                    .unwrap();
            }
            black_box(&local);
        });
        assert!(answers == nearest && answers == local);
        if round > 0 {
            for (bucket, dt) in times
                .iter_mut()
                .zip([load, build, query, scan, specialized])
            {
                bucket[round - 1] = dt;
            }
        }
    }
    println!("{KEYS} unique keys | {QUERIES} queries | {ROUNDS} measured rounds after warm-up | all answers match");
    for (name, mut bucket) in [
        "store",
        "index build",
        "indexed queries",
        "full-domain scan",
        "local Rust i64 scan",
    ]
    .into_iter()
    .zip(times)
    {
        bucket.sort_by(f64::total_cmp);
        println!(
            "{name}: {:.3} ms (range {:.3}..{:.3})",
            bucket[ROUNDS / 2],
            bucket[0],
            bucket[ROUNDS - 1]
        );
    }
}
