use geocpu::{Cpu, GeoAlu, GeoRam, Point, Program};

fn p(mm: [i64; 3]) -> Point {
    Point { frame: 7, mm }
}

#[test]
fn indexed_nearest_matches_exact_scan_over_full_i64_domain() {
    let mut s = 0x2da4e9782ab5deefu64;
    let mut next = || {
        p(std::array::from_fn(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s as i64
        }))
    };
    let mut memory = GeoRam::default();
    let mut keys = vec![];
    for _ in 0..1025 {
        let k = next();
        keys.push(k);
        memory.store(k, p([0; 3])).unwrap();
    }
    memory.prepare(7).unwrap();
    for q in [p([i64::MIN; 3]), p([i64::MAX; 3]), p([0; 3])]
        .into_iter()
        .chain((0..256).map(|_| next()))
    {
        assert_eq!(
            memory.nearest(q).unwrap(),
            GeoAlu::nearest(q, keys.iter().copied()).unwrap()
        );
    }
}

#[test]
fn lazy_build_replacement_insertion_and_frame_isolation() {
    let q = p([0; 3]);
    let other = Point { frame: 8, ..q };
    let mut memory = GeoRam::default();
    assert!(memory.prepare(7).is_err());
    assert!(memory.store(q, other).is_err());
    memory.store(other, other).unwrap();
    assert!(memory.nearest(q).is_err());
    for x in (-50..=50).filter(|x| *x != 0) {
        memory.store(p([x, 0, 0]), q).unwrap();
    }
    let left = p([-1, 0, 0]);
    assert_eq!(memory.nearest(q).unwrap(), left);
    memory.store(left, p([42; 3])).unwrap();
    assert_eq!(memory.nearest(q).unwrap(), left);
    assert_eq!(memory.lookup(left), Some(p([42; 3])));
    memory.store(q, left).unwrap();
    assert_eq!(memory.nearest(q).unwrap(), q);
    assert_eq!(memory.nearest(other).unwrap(), other);
}

#[test]
fn distances_with_a_carry_still_search_the_other_subtree() {
    let mut m = GeoRam::default();
    for x in 0..64 {
        let k = p([i64::MAX - x, i64::MAX, i64::MAX]);
        m.store(k, k).unwrap();
    }
    assert_eq!(
        m.nearest(p([i64::MIN; 3])).unwrap(),
        p([i64::MAX - 63, i64::MAX, i64::MAX])
    );
}

#[test]
fn ties_are_stable_across_the_buffer_separate_trees_and_consolidation() {
    let q = p([0; 3]);
    let left = p([-1, 0, 0]);
    let right = p([1, 0, 0]);
    for (old, new) in [(left, right), (right, left)] {
        let mut ram = GeoRam::default();
        for y in 1..=256 {
            ram.store(p([42, y, 0]), q).unwrap();
        }
        ram.store(old, q).unwrap();
        ram.prepare(7).unwrap();
        ram.store(new, old).unwrap();
        assert_eq!(ram.nearest(q).unwrap(), left);
        assert_eq!(ram.nearest(new).unwrap(), new);
        ram.store(new, q).unwrap();
        assert_eq!(ram.lookup(new), Some(q));
        // Fill the buffer so the two tied keys sit in different trees.
        for y in 1..64 {
            ram.store(p([-42, y, 0]), q).unwrap();
        }
        assert_eq!(ram.nearest(q).unwrap(), left);
        ram.prepare(7).unwrap();
        assert_eq!(ram.nearest(q).unwrap(), left);
    }
}

#[test]
fn pending_key_wins_by_one_beyond_u128() {
    // Both squared distances exceed u128 and differ by just one.
    let q = p([0; 3]);
    let (lo, hi) = (i64::MIN, i64::MAX);
    let query = p([hi, hi, 0]);
    let mut ram = GeoRam::default();
    for z in -64..0 {
        ram.store(p([lo, lo, z]), q).unwrap();
    }
    let closer = p([lo, lo, 0]);
    assert_eq!(ram.nearest(query).unwrap(), p([lo, lo, -1]));
    ram.store(closer, q).unwrap();
    assert_eq!(ram.nearest(query).unwrap(), closer);
}

#[test]
fn mixed_updates_match_a_scan_before_and_after_consolidation() {
    let mut ram = GeoRam::default();
    let mut keys = Vec::new();
    let mut s = 97u64;
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        s as i64
    };
    for n in [16, 1, 257, 3, 64, 137, 1, 409, 73, 512, 61] {
        for _ in 0..n {
            let key = p([next(), next(), next()]);
            ram.store(key, key).unwrap();
            keys.push(key);
        }
        for _ in 0..30 {
            let query = p([next(), next(), next()]);
            let expected = GeoAlu::nearest(query, keys.iter().copied()).unwrap();
            assert_eq!(ram.nearest(query).unwrap(), expected);
        }
        let last = *keys.last().unwrap();
        let other = Point { frame: 8, ..last };
        ram.store(other, other).unwrap();
        assert!(ram.store(last, other).is_err());
        assert_eq!(ram.lookup(last), Some(last));
        assert_eq!(ram.nearest(other).unwrap(), other);
    }
    ram.prepare(7).unwrap();
    for key in keys {
        assert_eq!(ram.nearest(key).unwrap(), key);
    }
}

#[test]
fn station_program_sees_each_write_and_loads_the_predecessor() {
    let program = Program::assemble(include_str!("../examples/stations.geo")).unwrap();
    let mut cpu = Cpu::default();
    let mut count = 0;
    cpu.run_inspected(&program, 3000, |cpu, word, _| {
        if word[0] == 0x06 {
            // LOAD
            count += 1;
            let x = count.min(240) * 1000;
            assert_eq!(cpu.point(4).unwrap().mm, [x, 0, 0]);
            assert_eq!(cpu.point(5).unwrap().mm, [x - 1000, 0, 0]);
        }
    })
    .unwrap();
    assert_eq!(count, 320);
    assert_eq!(cpu.distance(0).unwrap().0, 0.5);
}
#[test]
fn shared_frame_sees_buffer_and_concurrent_searches_match() {
    let mut ram = geocpu::GeoRam::default();
    let point = |x| geocpu::Point {
        frame: 2,
        mm: [x, 0, 0],
    };
    for i in 0..300 {
        ram.store(point(i), point(-i)).unwrap();
    }
    ram.prepare(2).unwrap();
    ram.store(point(1000), point(-1000)).unwrap();
    let view = ram.read_frame(2).unwrap();
    std::thread::scope(|s| {
        for i in [3, 65, 136, 250, 1000] {
            s.spawn(move || {
                assert_eq!(view.nearest_k(point(i), 3).unwrap()[0], point(i));
                assert_eq!(view.lookup(point(i)), Some(point(-i)));
            });
        }
    });
    assert!(view
        .nearest(geocpu::Point {
            frame: 1,
            ..point(0)
        })
        .is_err());
    assert!(view.nearest_k(point(0), 0).is_err());
}
