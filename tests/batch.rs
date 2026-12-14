use geocpu::{BatchOutput, BatchPlan, Cpu, GeoAlu, Point, PointBlock, Program, Radius};
fn p(mm: [i64; 3]) -> Point {
    Point { frame: 1, mm }
}

#[test]
fn compare_compiled_templates_with_interpreter_on_odd_sized_blocks() {
    for source in [
        include_str!("../examples/distance.geo"),
        include_str!("../examples/radius.geo"),
        include_str!("../examples/window.geo"),
    ] {
        let code = Program::assemble(source).unwrap();
        let plan = BatchPlan::compile(&code).unwrap();
        let mut block = PointBlock::new(p([-13, 20, 7]));
        for n in [0, 1, 3, 7, 8, 31, 64, 65, 1031] {
            while block.len() < n {
                let k = block.len() as i64;
                let point = match k {
                    0 => [3000, 4000, 0],
                    1 => [5000, 0, 1],
                    2 => [-5000, 5000, 3000],
                    _ => [
                        k * 37 % 14001 - 7000,
                        k * 233 % 16001 - 8000,
                        k * 193 % 7001 - 2000,
                    ],
                };
                block.push(p(point)).unwrap();
            }
            let out = plan.run(&block).unwrap();
            let mut cpu = Cpu::default();
            for i in 0..n {
                cpu.set_point(0, block.point(i).unwrap()).unwrap();
                cpu.run_quiet(&code).unwrap();
                match &out {
                    BatchOutput::Mask(v) => assert_eq!(v[i], u8::from(cpu.flag(0).unwrap())),
                    BatchOutput::Metres(v) => {
                        assert!((v[i] - cpu.distance(0).unwrap().0).abs() < 1e-12)
                    }
                }
            }
        }
    }
}

#[test]
fn offsets_keep_every_millimetre_and_reject_bad_inputs_atomically() {
    let o = p([i64::MAX, i64::MIN, 0]);
    let mut b = PointBlock::new(o);
    let a = p([i64::MAX - 1, i64::MIN + 2, 2]);
    b.push(a).unwrap();
    assert!(b.push(Point { frame: 2, ..o }).is_err());
    assert!(b.push(p([i64::MIN; 3])).is_err());
    assert_eq!(b.point(0), Some(a));
    assert_eq!(b.point(1), None);
    assert_eq!(b.len(), 1);
    let d = BatchPlan::Distance(o);
    assert_eq!(d.run(&b).unwrap(), BatchOutput::Metres(vec![0.003]));
    assert!(d.distances_into(&b, &mut []).is_err());
    assert!(d.mask_into(&b, &mut [0]).is_err());
    assert!(BatchPlan::Within(o, Radius(3))
        .distances_into(&b, &mut [0.0])
        .is_err());
    b.clear(Point { frame: 2, ..o });
    assert!(b.is_empty());
    assert!(d.run(&b).is_err());
}

#[test]
fn exact_closed_sphere_near_both_fast_and_fallback_thresholds() {
    let mut b = PointBlock::new(p([0; 3]));
    let m = i64::from(i32::MIN);
    for r in [0, (1 << 26) - 1, 1 << 26, (1 << 26) + 1, u32::MAX] {
        let radius = Radius(r);
        let c = p([m, 0, 0]);
        b.clear(p([0; 3]));
        for k in 0..129 {
            b.push(p([m + i64::from(r), k % 2, 0])).unwrap();
        }
        let BatchOutput::Mask(v) = BatchPlan::Within(c, radius).run(&b).unwrap() else {
            panic!()
        };
        for (k, result) in v.iter().enumerate() {
            assert_eq!(*result, u8::from(k % 2 == 0));
        }
    }
    assert!(!GeoAlu::within(p([i64::MIN; 3]), p([i64::MAX; 3]), Radius(u32::MAX)).unwrap());
    assert!(GeoAlu::within(
        p([0; 3]),
        Point {
            frame: 0,
            mm: [0; 3]
        },
        Radius(0)
    )
    .is_err());
}

#[test]
fn far_centres_and_clipped_boxes_match_scalar_results() {
    let mut b = PointBlock::new(p([0; 3]));
    for x in [i32::MIN, 0, i32::MAX] {
        b.push(p([x.into(), 0, 0])).unwrap();
    }
    let center = p([i64::from(i32::MAX) + 1, 0, 0]);
    assert_eq!(
        BatchPlan::Within(center, Radius(1)).run(&b).unwrap(),
        BatchOutput::Mask(vec![0, 0, 1])
    );
    let BatchOutput::Metres(v) = BatchPlan::Distance(center).run(&b).unwrap() else {
        panic!()
    };
    assert_eq!(v[2], 0.001);
    for (lo, hi, expected) in [
        (p([i64::MIN; 3]), p([i64::MAX; 3]), vec![1, 1, 1]),
        (center, p([i64::MAX; 3]), vec![0, 0, 0]),
        (p([0; 3]), p([i64::MAX; 3]), vec![0, 1, 1]),
    ] {
        assert_eq!(
            BatchPlan::Inside(GeoAlu::bounds(lo, hi).unwrap())
                .run(&b)
                .unwrap(),
            BatchOutput::Mask(expected)
        );
    }
}

#[test]
fn compiler_rejects_mutation_control_flow_and_missing_operands() {
    for s in [
        "",
        "GDIST D0 P0 P0",
        "POINT P0 1 0 0 0\nGDIST D0 P0 P0",
        "STORE P0 P1\nGDIST D0 P0 P1",
        "JMP a\na:\nGDIST D0 P0 P1",
        "GBOUND B1 P0 P1\nGINSIDE F0 P0 B1",
        "POINT P1 1 0 0 0\nGWITHIN F0 P0 P1 R2",
        "GINSIDE F3 P0 B3",
        "POINT P1 1 0 0 0\nGDIST D0 P1 P0",
        "POINT P1 1 0 0 0\nGDIST D0 P0 P1\nHALT",
    ] {
        assert!(
            BatchPlan::compile(&Program::assemble(s).unwrap()).is_err(),
            "{s}"
        );
    }
}
