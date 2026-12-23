use geocpu::{BatchPlan, Cpu, GeoRam, Point, Program};

fn p(mm: [i64; 3]) -> Point {
    Point { frame: 3, mm }
}

#[test]
fn k_counts_unique_addresses_in_the_query_frame() {
    let mut ram = GeoRam::default();
    let q = p([0; 3]);
    let other = Point { frame: 7, ..q };
    ram.store(other, other).unwrap();
    assert!(ram.nearest_k(q, 1).is_err());
    assert!(ram.nearest_k(q, 2).is_err());
    let keys = [q, p([-1, 0, 0]), p([0, -1, 0]), p([0, 0, -1]), p([1, 0, 0])];
    for key in keys.into_iter().rev() {
        ram.store(key, q).unwrap();
        ram.store(key, keys[1]).unwrap();
    }
    assert!(ram.nearest_k(q, 0).is_err());
    assert_eq!(ram.nearest_k(q, 1).unwrap(), [ram.nearest(q).unwrap()]);
    assert_eq!(ram.nearest_k(q, 3).unwrap(), keys[..3]);
    assert_eq!(ram.nearest_k(q, usize::MAX).unwrap(), keys);
    assert_eq!(ram.nearest_k(other, 3).unwrap(), [other]);
}

#[test]
fn mixed_writes_and_merges_match_a_full_lexicographic_sort() {
    let mut ram = GeoRam::default();
    let mut keys = std::collections::BTreeSet::new();
    let mut seed = 0x72939684u32;
    let mut point = || {
        p(std::array::from_fn(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            i64::from((seed >> 8) % 31) - 15
        }))
    };
    // A small grid creates repeated keys and ties at the kth position.
    for count in [16, 1, 503, 63, 1, 9, 64, 113, 1, 255, 510, 1024, 33, 0] {
        for _ in 0..count {
            let key = point();
            keys.insert(key);
            ram.store(key, point()).unwrap();
        }
        if count == 0 {
            ram.prepare(3).unwrap();
        }
        for q in [p([0; 3]), point(), point(), p([-50, 20, -50])] {
            let mut reference: Vec<_> = keys.iter().copied().collect();
            reference.sort_by_key(|key| {
                let d2: i64 = key.mm.iter().zip(q.mm).map(|(x, y)| (x - y).pow(2)).sum();
                (d2, *key)
            });
            for k in [3, 1, 2, 8, 16, 17, 64, 129] {
                assert_eq!(
                    ram.nearest_k(q, k).unwrap(),
                    reference[..k.min(reference.len())]
                );
            }
        }
    }
}

#[test]
fn one_unit_beyond_128_bits_decides_the_last_place() {
    let mut ram = GeoRam::default();
    let (lo, hi) = (i64::MIN, i64::MAX);
    let query = p([hi, hi, 0]);
    for z in -512..0 {
        let key = p([lo, lo, z]);
        ram.store(key, key).unwrap();
    }
    ram.prepare(3).unwrap();
    for z in 1..=64 {
        let key = p([lo, lo, z]);
        ram.store(key, key).unwrap();
    }
    let minus = p([lo, lo, -1]);
    let plus = p([lo, lo, 1]);
    let middle = p([lo, lo, 0]);
    assert_eq!(ram.nearest_k(query, 2).unwrap(), [minus, plus]);
    ram.store(middle, middle).unwrap();
    assert_eq!(ram.nearest_k(query, 2).unwrap(), [middle, minus]);
    ram.prepare(3).unwrap();
    assert_eq!(ram.nearest_k(query, 3).unwrap(), [middle, minus, plus]);
}

#[test]
fn assembler_checks_count_and_destination_range() {
    let program = Program::assemble("GKNN P15 P1 1\nGKNN P0 P15 16").unwrap();
    assert_eq!(program.words(), [[0x1a, 15, 1, 1], [0x1a, 0, 15, 16]]);
    for bad in [
        "GKNN P0 P1",
        "GKNN P0 P1 3 4",
        "GKNN P0 V0 2",
        "GKNN V1 P0 1",
        "GKNN P0 P0 -1",
        "GKNN P0 P0 0",
        "GKNN P0 P0 17",
        "GKNN P15 P0 2",
        "GKNN P1 P0 16",
        "GKNN P0 P1 256",
        "GKNN P1 P0 R0",
    ] {
        assert!(Program::assemble(bad).is_err(), "{bad}");
    }
    let query = Program::assemble("GKNN P1 P0 3").unwrap();
    assert!(BatchPlan::compile(&query).is_err());
}

#[test]
fn full_bank_writes_read_the_query_first_and_preserve_values() {
    let mut cpu = Cpu::default();
    let query = p([40, 0, 0]);
    cpu.set_point(15, query).unwrap();
    for x in 0..16 {
        cpu.memory_mut().store(p([x, 0, 0]), p([-x, 0, 0])).unwrap();
    }
    let program = Program::assemble("GKNN P0 P15 16\nLOAD P15 P0").unwrap();
    let mut seen = 0;
    cpu.run_inspected(&program, 2, |machine, _, trace| {
        if machine.pc() == 0 {
            for i in 0..16 {
                assert_eq!(machine.point(i), Some(p([15 - i as i64, 0, 0])));
            }
            assert_eq!(trace.split(" | ").count(), 16);
        }
        seen += 1;
    })
    .unwrap();
    assert_eq!(seen, 2);
    assert_eq!(cpu.point(15), Some(p([-15, 0, 0])));
}

#[test]
fn a_fault_does_not_partially_update_the_destination_registers() {
    let mut cpu = Cpu::default();
    let q = p([0; 3]);
    cpu.set_point(4, q).unwrap();
    cpu.set_point(5, p([22; 3])).unwrap();
    let program = Program::assemble("STORE P4 P5\nGKNN P4 P4 3").unwrap();
    let mut trace = Vec::new();
    let err = cpu.run(&program, |pc, _, _| trace.push(pc)).unwrap_err();
    assert!(err.contains("line 2, pc 1") && err.contains("found 1"));
    assert_eq!(trace, [0]);
    assert_eq!(cpu.point(4), Some(q));
    assert_eq!(cpu.point(5), Some(p([22; 3])));
    assert_eq!(cpu.point(6), None);
    assert_eq!(cpu.lookup(q), cpu.point(5));
    let uninitialized = Program::assemble("GKNN P4 P6 1").unwrap();
    assert!(cpu
        .run_quiet(&uninitialized)
        .unwrap_err()
        .contains("uninitialized P6"));
    assert_eq!(cpu.point(4), Some(q));
}

#[test]
fn example_returns_three_addresses_and_reports_the_tie() {
    let program = Program::assemble(include_str!("../examples/knn.geo")).unwrap();
    let mut cpu = Cpu::default();
    cpu.run_quiet(&program).unwrap();
    assert_eq!(cpu.point(5), cpu.point(2));
    assert_eq!(cpu.point(6), cpu.point(3));
    assert_eq!(cpu.point(7), cpu.point(1));
    assert_eq!(cpu.distance(0).unwrap().0, 2.0);
    assert_eq!(cpu.distance(1).unwrap().0, 3.0);
    assert_eq!(cpu.distance(2), cpu.distance(1));
}
