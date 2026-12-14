use geocpu::{GeoAlu, GeoRam, Point};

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
