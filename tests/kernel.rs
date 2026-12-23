use geocpu::{BatchPlan, Cpu, Kernel, Point, PointBlock, Program};
fn p(x: i64) -> Point {
    Point {
        frame: 1,
        mm: [x, 0, 0],
    }
}

#[test]
fn hardware_words_keep_opcode_operands_and_reject_lossy_lowering() {
    let compile = |s: &str| Kernel::compile(&Program::assemble(s).unwrap()).unwrap();
    let source = include_str!("../examples/clip.geo");
    let plan = compile(source);
    let words = plan.fpga_words(p(500)).unwrap();
    assert_eq!(words.len(), 4);
    assert_eq!(words[0][..4], [0x10, 0, 0, 0]);
    assert_eq!(words[0][4..8], (-5500i32).to_be_bytes());
    assert_eq!(words[0][16..20], 4500i32.to_be_bytes());
    assert_eq!(words[1][4..8], (-500i32).to_be_bytes());
    assert_eq!(words[1][28..], 5000u32.to_be_bytes());
    assert_eq!(words[2][..4], [0x20, 1, 1, 0]);
    assert_eq!(words[3][..4], [0x1d, 2, 0, 1]);
    assert!(plan.fpga_words(p(i64::MAX)).is_err());
    assert!(plan.fpga_words(Point { frame: 0, ..p(0) }).is_err());
    assert!(compile(include_str!("../examples/distance.geo"))
        .fpga_words(p(0))
        .is_err());
    assert!(compile(&format!("{source}{}", "\nGNOT F2 F2".repeat(13)))
        .fpga_words(p(0))
        .is_err());
}

#[test]
fn flag_reuse_and_compiled_output_match_vm() {
    for extra in ["", "\nGOR F2 F2 F1", "\nGXOR F2 F2 F0", "\nGNOT F2 F1"] {
        let code =
            Program::assemble(&(include_str!("../examples/clip.geo").to_owned() + extra)).unwrap();
        let kernel = Kernel::compile(&code).unwrap();
        assert!(BatchPlan::compile(&code).is_err());
        let mut block = PointBlock::new(p(1));
        let mut expected = Vec::new();
        for x in [-5001, -5000, 0, 3000, 5000, 5001, 6000] {
            let q = Point {
                frame: 1,
                mm: [x, 4000, 1],
            };
            block.push(q).unwrap();
            let mut cpu = Cpu::default();
            cpu.set_point(0, q).unwrap();
            cpu.run_quiet(&code).unwrap();
            expected.push(u8::from(cpu.flag(2).unwrap()));
        }
        let mut out = vec![0; block.len()];
        kernel.mask_into(&block, &mut out).unwrap();
        assert_eq!(out, expected);
        assert!(kernel.mask_into(&block, &mut out[1..]).is_err());
    }
}

#[test]
fn compiler_rejects_bad_dataflow() {
    for body in [
        "GNOT F0 F1",
        "GAND F1 F0 F8",
        "STORE P0 P1",
        "HALT",
        "GDIST D0 P0 P1",
        "GWITHIN F3 P0 P2 R0",
        "POINT P3 1 0 0 0",
    ] {
        let text =
            format!("POINT P1 1 0 0 0\nPOINT P2 2 0 0 0\nRADIUS R0 9\nGWITHIN F0 P0 P1 R0\n{body}");
        assert!(
            Kernel::compile(&Program::assemble(&text).unwrap()).is_err(),
            "{body}"
        );
    }
    let code = Program::assemble("GAND F0 F0 F1").unwrap();
    assert!(Cpu::default().run_quiet(&code).is_err());
    assert!(Program::assemble("GNOT F1 P0").is_err());
}

#[test]
fn grfit_atomic_registers_consensus_and_full_count_encoding() {
    let code = Program::assemble("RADIUS R12 0\nGRFIT N15 D14 P9 R12 7").unwrap();
    assert_eq!(code.words()[1], [0x21, 0xef, 0xc9, 7]);
    let mut cpu = Cpu::default();
    cpu.set_point(9, p(0)).unwrap();
    for mm in [
        [0, 0, 0],
        [1, 0, 0],
        [2, 0, 0],
        [0, 2, 0],
        [1, 2, 0],
        [2, 2, 0],
        [1, 1, 1000],
    ] {
        let a = Point { frame: 1, mm };
        cpu.memory_mut().store(a, a).unwrap();
    }
    let mut line = String::new();
    cpu.run(&code, |_, _, s| line = s.to_string()).unwrap();
    assert!(line.contains("N15") && line.contains("D14"));
    assert_eq!(cpu.normal(15).unwrap().xyz(), [0., 0., 1.]);
    assert_eq!(cpu.distance(14).unwrap().0, 0.);
    for s in ["GRFIT N15 D14 P9 R12 255", "GRFIT N15 D14 P9 R6 7"] {
        assert!(cpu.run_quiet(&Program::assemble(s).unwrap()).is_err());
        assert_eq!(cpu.normal(15).unwrap().xyz(), [0., 0., 1.]);
        assert_eq!(cpu.distance(14).unwrap().0, 0.);
    }
    assert!(Program::assemble("GRFIT N0 D0 P0 R0 2").is_err());
}
