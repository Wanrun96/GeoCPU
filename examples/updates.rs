//! How much does a nearest-address query cost after a write?
#[allow(dead_code)] // Only the generator and timing helpers are shared.
mod bench;

use bench::{CENTER, ROUNDS};
use geocpu::{GeoAlu, GeoRam};
use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn main() {
    let (initial, count) = match std::env::args().nth(1).as_deref() {
        None => (65_536, 64),
        Some("--long") => (65_536, 1024),
        // Grow the initial tree to twice its size, forcing a full merge.
        Some("--grow") => (1024, 1024),
        _ => panic!("usage: updates [--long | --grow]"),
    };
    // Each group of writes is followed by the same number of queries.
    let cases = [
        ("replace 1, query 1", 0, 1),
        ("insert 1, query 1", initial, 1),
        ("insert 8, query 8", initial, 8),
        ("insert 64, query 64", initial, 64),
    ];
    let mut keys = bench::points(initial + 2 * count);
    let mut queries = keys.split_off(initial + count);
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len());
    // Half the queries probe just beside a new key, making a stale index visible.
    for i in (0..count).step_by(2) {
        queries[i] = keys[initial + i];
        queries[i].mm[0] += 1;
    }

    // Each schedule exposes a different prefix of keys. Check that exact prefix.
    let expected = cases.map(|(_, start, group)| {
        let mut answers = vec![CENTER; count];
        for (i, &q) in queries.iter().enumerate() {
            let end = initial.max(start + (i / group + 1) * group);
            answers[i] = GeoAlu::nearest(q, keys[..end].iter().copied()).unwrap();
        }
        answers
    });

    let mut active = cases.map(|_| [0.0; ROUNDS]);
    let mut total = active;
    let mut latency = cases.map(|_| Vec::with_capacity(count * ROUNDS));
    let mut samples = vec![Duration::ZERO; count];
    for round in 0..=ROUNDS {
        for offset in 0..cases.len() {
            let case = (round + offset) % cases.len();
            let (_, start, group) = cases[case];
            let writes = &keys[start..start + count];
            let mut ram = GeoRam::default();
            for &key in &keys[..initial] {
                ram.store(key, key).unwrap();
            }
            ram.prepare(CENTER.frame).unwrap();
            let mut answers = vec![CENTER; count];
            let begin = Instant::now();
            for first in (0..count).step_by(group) {
                for &key in &writes[first..first + group] {
                    ram.store(key, CENTER).unwrap();
                }
                for i in first..first + group {
                    let t = Instant::now();
                    answers[i] = ram.nearest(queries[i]).unwrap();
                    samples[i] = t.elapsed();
                }
            }
            black_box(&answers);
            let elapsed = begin.elapsed();
            // End both versions with a single ready-to-query tree.
            ram.prepare(CENTER.frame).unwrap();
            black_box(&ram);
            let complete = begin.elapsed();
            assert_eq!(answers, expected[case]);
            assert!(writes.iter().all(|&key| ram.lookup(key) == Some(CENTER)));
            assert_eq!(ram.nearest(queries[count - 1]).unwrap(), answers[count - 1]);
            if round > 0 {
                active[case][round - 1] = elapsed.as_secs_f64() * 1000.0;
                total[case][round - 1] = complete.as_secs_f64() * 1000.0;
                latency[case].extend_from_slice(&samples);
            }
        }
    }
    println!("GeoCPU {} | {initial} initial keys | {count} writes + {count} queries | {ROUNDS} measured rounds after warm-up | all answers match", env!("CARGO_PKG_VERSION"));
    for (case, (label, _, group)) in cases.into_iter().enumerate() {
        println!("{label}");
        bench::report("  mixed", &mut active[case]);
        bench::report("  including final prepare", &mut total[case]);
        let times = &mut latency[case];
        if initial == count {
            // In the insertion cases the first query in the final group
            // merges the initial tree. Keep that cost visible even at p99.
            let mut last: Vec<_> = times
                .chunks_exact(count)
                .map(|r| r[count - group])
                .collect();
            last.sort_unstable();
            let median_us = last[ROUNDS / 2].as_secs_f64() * 1e6;
            println!("  first query after final write, median {median_us:.3} us");
        }
        times.sort_unstable();
        let us = |p: usize| times[(p * times.len()).div_ceil(100) - 1].as_secs_f64() * 1e6;
        println!(
            "  query p95 {:.3} us, p99 {:.3} us, max {:.3} us",
            us(95),
            us(99),
            us(100)
        );
    }
}
