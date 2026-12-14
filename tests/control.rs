use geocpu::{Cpu, Program, Radius};

#[test]
fn walk_stops_on_first_point_outside() {
    let code = Program::assemble(include_str!("../examples/walk.geo")).unwrap();
    assert_eq!(code.words()[6], [0x17, 0, 4, 0]);
    let mut cpu = Cpu::default();
    let mut path = vec![];
    cpu.run_limited(&code, 15, |pc, _, _| path.push(pc))
        .unwrap();
    assert_eq!(path, [0, 1, 2, 3, 4, 5, 6, 4, 5, 6, 4, 5, 6, 7, 8]);
    assert_eq!(cpu.pc(), 9);
    assert_eq!(cpu.radius(0), Some(Radius(5000)));
    assert_eq!(cpu.distance(0).unwrap().0, 6.0);
    assert_eq!(cpu.flag(0), Some(false));
}

#[test]
fn closed_sphere_and_forward_branches() {
    let code = Program::assemble(
        "POINT P0 1 0 0 0
POINT P1 1 3 4 0
RADIUS R15 5
GWITHIN F14 P1 P0 R15
JFALSE F14 fail
JMP smaller
fail:
LOAD P9 P8
smaller:
RADIUS R1 4
GWITHIN F0 P1 P0 R1
JFALSE F0 stop
JMP fail
stop:
HALT
JMP fail",
    )
    .unwrap();
    assert_eq!(code.words()[3], [0x15, 14, 1, 0xf0]);
    let mut cpu = Cpu::default();
    cpu.run_quiet(&code).unwrap();
    assert_eq!(cpu.flag(14), Some(true));
    assert_eq!(cpu.flag(0), Some(false));
    assert_eq!(cpu.pc(), code.words().len());
}

#[test]
fn traps_at_fault_with_previous_state_intact() {
    let mut cpu = Cpu::default();
    let spin = Program::assemble("RADIUS R0 9\nloop_1:\nJMP loop_1").unwrap();
    let mut count = 0;
    let err = cpu.run_limited(&spin, 3, |_, _, _| count += 1).unwrap_err();
    assert_eq!(count, 3);
    assert_eq!(err, "line 3, pc 1: instruction limit exceeded");
    assert_eq!(cpu.pc(), 1);
    assert_eq!(cpu.radius(0), Some(Radius(9)));
    for (source, reason) in [
        ("JTRUE F0 end\nend:", "uninitialized F0"),
        ("POINT P0 1 0 0 0\nGWITHIN F0 P0 P0 R1", "uninitialized R1"),
        ("POINT P1 2 0 0 0\nGWITHIN F0 P0 P1 R0", "frame mismatch"),
    ] {
        assert!(cpu
            .run_quiet(&Program::assemble(source).unwrap())
            .unwrap_err()
            .contains(reason));
        assert_eq!(cpu.flag(0), None);
    }
}

#[test]
fn checks_labels_literals_and_target_width() {
    for s in [
        "1a:",
        "bad-label:",
        "a: HALT",
        "a:\na:",
        "JMP absent",
        "JFALSE D0 end\nend:",
        "RADIUS R0 -1",
        "RADIUS R1 4294967296",
        "HALT P1",
        "GWITHIN F0 P1 P2 D0",
    ] {
        assert!(Program::assemble(s).is_err(), "{s}");
    }
    let source = format!("JMP finish\n{}finish:", "HALT\n".repeat(256));
    let p = Program::assemble(&source).unwrap();
    assert_eq!(p.words()[0], [0x16, 0, 1, 1]);
    Cpu::default().run_limited(&p, 1, |_, _, _| {}).unwrap();
    let source = format!("JMP finish\n{}finish:", "HALT\n".repeat(65535));
    assert!(Program::assemble(&source).unwrap_err().contains("16 bits"));
}
