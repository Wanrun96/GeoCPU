use geocpu::*;
fn run(cpu: &mut Cpu, s: &str) -> Result<(), String> {
    cpu.run(&Program::assemble(s)?, |_, _, _| {})
}
#[test]
fn demo() {
    let mut c = Cpu::default();
    run(&mut c, include_str!("../demo.geo")).unwrap();
    assert_eq!(c.vector(0).unwrap().mm, [0, 0, 12500]);
    assert_eq!(c.distance(0), Some(Metres(12.5)));
    assert_eq!(c.distance(1), Some(Metres(10.0)));
    assert_eq!(c.point(4), c.point(1));
}
#[test]
fn types() {
    for s in [
        "MOVE P0 P1 P2",
        "DIST P0 P1 P2",
        "ADD P0 P1 P2",
        "POINT P16 1 1 2 3",
        "POINT P1 1 0.1 2 3",
        "LOAD P1",
    ] {
        assert!(Program::assemble(s).is_err());
    }
}
#[test]
fn address_by_value() {
    let mut c = Cpu::default();
    run(
        &mut c,
        "POINT P0 1 4 5 6\nPOINT P1 1 7 8 9\nSTORE P0 P1\nPOINT P2 1 4 5 6\nLOAD P3 P2",
    )
    .unwrap();
    assert_eq!(c.point(3), c.point(1));
    assert!(run(&mut c, "POINT P2 2 4 5 6\nLOAD P3 P2")
        .unwrap_err()
        .contains("unmapped"));
    assert_eq!(c.point(3), c.point(1));
}
#[test]
fn frames() {
    for op in [
        "DIST D0 P0 P1",
        "STORE P0 P1",
        "DELTA V0 P0 P1",
        "MOVE P0 P0 V0",
    ] {
        let mut c = Cpu::default();
        assert!(run(
            &mut c,
            &format!("POINT P0 1 0 0 0\nPOINT P1 2 0 0 0\nVECTOR V0 2 0 0 0\n{op}")
        )
        .unwrap_err()
        .contains("frame mismatch"));
        assert_eq!(c.pc(), 3);
    }
}
#[test]
fn overflow() {
    let mut c = Cpu::default();
    assert!(run(
        &mut c,
        "POINT P0 1 9223372036854775807 0 0\nVECTOR V0 1 1 0 0\nMOVE P0 P0 V0"
    )
    .unwrap_err()
    .contains("overflow"));
    assert_eq!(c.point(0).unwrap().mm[0], i64::MAX);
}
#[test]
fn precision() {
    let mut c = Cpu::default();
    run(&mut c,"POINT P0 1 9223372036854775807 0 0\nPOINT P1 1 9223372036854775806 0 0\nDIST D0 P1 P0\nDELTA V0 P0 P1\nMOVE P0 P0 V0").unwrap();
    assert_eq!(c.distance(0), Some(Metres(0.001)));
    assert_eq!(c.point(0), c.point(1));
}
#[test]
fn empty_register() {
    assert!(run(&mut Cpu::default(), "LOAD P1 P0")
        .unwrap_err()
        .contains("uninitialized"));
}
#[test]
fn encoding() {
    assert_eq!(
        Program::assemble("DIST D3 P1 P15").unwrap().words(),
        &[[4, 3, 1, 15]]
    );
}
