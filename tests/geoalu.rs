use geocpu::{Cpu, Degrees, Metres, Point, Program};

fn run(cpu: &mut Cpu, source: &str) -> Result<(), String> {
    cpu.run_quiet(&Program::assemble(source)?)
}
fn trace(program: &Program) -> String {
    let mut result = String::new();
    Cpu::default()
        .run(program, |pc, w, desc| {
            result.push_str(&format!("{pc:04}  {w:02X?}  {desc}\n"));
        })
        .unwrap();
    result
}

#[test]
fn old_demo_and_trace_remain_compatible() {
    let demo = Program::assemble(include_str!("../demo.geo")).unwrap();
    assert_eq!(
        trace(&demo),
        include_str!("../trace.txt").replace("\r\n", "\n")
    );
    let old = Program::assemble("MOVE P1 P2 V3\nDIST D3 P1 P2").unwrap();
    let new = Program::assemble("GMOVE P1 P2 V3\nGDIST D3 P1 P2").unwrap();
    assert_eq!(old.words(), new.words());
}

#[test]
fn roof_demo_checks_every_result_bank() {
    let program = Program::assemble(include_str!("../examples/roof.geo")).unwrap();
    let mut cpu = Cpu::default();
    let mut count = 0;
    cpu.run(&program, |_, _, _| count += 1).unwrap();
    assert_eq!(count, program.words().len());
    assert_eq!(cpu.pc(), count);
    assert_eq!(cpu.normal(0), cpu.normal(1));
    assert_eq!(cpu.area_vector(0).unwrap().mm2, [24000000, 0, 48000000]);
    assert!((cpu.angle(0).unwrap().0 - 26.56505117707799).abs() < 1e-10);
    assert_eq!(cpu.angle(1), Some(Degrees(90.0)));
    assert_eq!(cpu.angle(2).unwrap().0, -cpu.angle(0).unwrap().0);
    assert_eq!(cpu.angle(3), Some(Degrees(90.0)));
    assert_eq!(cpu.bounds(0).unwrap().max_mm, [6000, 0, 20000]);
    assert_eq!(cpu.flag(0), Some(true));
    assert_eq!(cpu.point(3).unwrap().mm, [3000, 0, 18500]);
    assert_eq!(cpu.vector(3).unwrap().mm, [0, 6000, -3000]);
    assert_eq!(cpu.point(5), cpu.point(2));
    assert!((cpu.distance(1).unwrap().0 - 13f64.sqrt()).abs() < 1e-12);
}

#[test]
fn assembler_enforces_units_arities_and_finite_angles() {
    for s in [
        "ANGLE A0 NaN",
        "ANGLE A0 -inf",
        "ANGLE A0 1e500",
        "ANGLE A0 1 2",
        "GANGLE D0 V0 V1",
        "GROTATE V0 V1 V2 D0",
        "GROTATE V0 V1 V2 A16",
        "GMOVE P1 P2 C0",
        "GSLOPE A0 V0",
        "GASPECT A0 P0",
        "GINSIDE F0 B2 P1",
        "GNORMAL N0 P1 P2",
        "GNEAR P0 P1 P2",
    ] {
        assert!(Program::assemble(s).is_err(), "{s}");
    }
}

#[test]
fn packed_registers_and_overloads_use_distinct_words() {
    let p=Program::assemble("GROTATE V15 V14 V13 A12\nGNORMAL N15 P14 P13 P12\nGNORMAL N15 C12\nGSLOPE A15 N0\nGSLOPE A15 P14 P13").unwrap();
    assert_eq!(
        p.words(),
        &[
            [0x0e, 15, 14, 0xcd],
            [0x13, 15, 14, 0xcd],
            [0x0b, 15, 12, 0],
            [0x0c, 15, 0, 0],
            [0x12, 15, 14, 13]
        ]
    );
    let mut c = Cpu::default();
    run(
        &mut c,
        "VECTOR V14 1 0 1 0\nVECTOR V13 1 0 0 1\nANGLE A12 90\nGROTATE V15 V14 V13 A12",
    )
    .unwrap();
    assert_eq!(c.vector(15).unwrap().mm, [-1, 0, 0]);
}

#[test]
fn frame_mismatch_is_checked_by_each_relevant_opcode() {
    for op in [
        "GMID P0 P0 P1",
        "GANGLE A0 V0 V1",
        "GCROSS C0 V0 V1",
        "GROTATE V0 V0 V1 A0",
        "GSLOPE A0 P0 P1",
        "GNORMAL N0 P0 P2 P1",
        "GBOUND B1 P0 P1",
        "GINSIDE F0 P1 B0",
    ] {
        let mut cpu = Cpu::default();
        run(&mut cpu,"POINT P0 1 0 0 0\nPOINT P1 2 0 0 1\nPOINT P2 1 0 1 0\nVECTOR V0 1 1 0 0\nVECTOR V1 2 0 1 0\nANGLE A0 0\nGBOUND B0 P0 P2").unwrap();
        assert!(
            run(&mut cpu, op).unwrap_err().contains("frame mismatch"),
            "{op}"
        );
    }
}

#[test]
fn nearest_returns_the_key_and_load_follows_it() {
    let mut c = Cpu::default();
    run(
        &mut c,
        "POINT P0 1 -2 0 0\nPOINT P1 1 2 0 0\nPOINT P2 1 0 0 0\nPOINT P3 2 0 0 0\nSTORE P3 P3",
    )
    .unwrap();
    assert!(run(&mut c, "GNEAR P2 P2")
        .unwrap_err()
        .contains("no stored address"));
    run(
        &mut c,
        "STORE P1 P0\nSTORE P0 P1\nGNEAR P2 P2\nLOAD P4 P2\nGNEAR P5 P1",
    )
    .unwrap();
    assert_eq!(c.point(2), c.point(0));
    assert_eq!(c.point(4), c.point(1));
    assert_eq!(c.point(5), c.point(1));
}

#[test]
fn failed_instruction_leaves_pc_and_destination_unchanged() {
    let body="# flat roof\nPOINT P0 5 0 0 0\nPOINT P1 5 1 0 0\nPOINT P2 5 0 1 0\nGNORMAL N0 P0 P1 P2\nANGLE A0 17\nGASPECT A0 N0\nANGLE A1 42";
    for quiet in [true, false] {
        let mut c = Cpu::default();
        let pr = Program::assemble(body).unwrap();
        let err = if quiet {
            c.run_quiet(&pr)
        } else {
            c.run(&pr, |_, _, _| {})
        }
        .unwrap_err();
        assert_eq!(err, "line 7, pc 5: undefined aspect: horizontal plane");
        assert_eq!(c.pc(), 5);
        assert_eq!(c.angle(0), Some(Degrees(17.0)));
        assert_eq!(c.angle(1), None);
    }
}

#[test]
fn host_can_reuse_a_program_and_bind_new_points() {
    let code = Program::assemble("GDIST D0 P0 P1").unwrap();
    let mut c = Cpu::default();
    let origin = Point {
        frame: 1,
        mm: [0; 3],
    };
    assert!(c.set_point(16, origin).is_err());
    c.set_point(0, origin).unwrap();
    for x in 0..100 {
        c.set_point(
            1,
            Point {
                mm: [x * 1000, 0, 0],
                ..origin
            },
        )
        .unwrap();
        c.run_quiet(&code).unwrap();
        assert_eq!(c.distance(0), Some(Metres(x as f64)));
    }
}

#[test]
fn angle_and_coordinates_share_the_16_bit_literal_pool() {
    let mut source = "ANGLE A0 1\n".repeat(256);
    source.push_str("POINT P0 1 -1 0 0\nANGLE A1 -12.5");
    let program = Program::assemble(&source).unwrap();
    assert_eq!(program.words()[256], [0, 0, 0, 1]);
    assert_eq!(program.words()[257], [7, 1, 1, 1]);
    let mut c = Cpu::default();
    c.run_quiet(&program).unwrap();
    assert_eq!(c.point(0).unwrap().mm, [-1, 0, 0]);
    assert_eq!(c.angle(1), Some(Degrees(-12.5)));
    let full = "ANGLE A0 1\n".repeat(65536);
    assert_eq!(
        Program::assemble(&full).unwrap().words().last(),
        Some(&[7, 0, 255, 255])
    );
    assert!(Program::assemble(&(full + "POINT P1 1 0 0 0"))
        .unwrap_err()
        .contains("literal pool full"));
}
