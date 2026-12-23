//! Load images from the real compiler. The independent scalar interpreter
//! supplies each expected decision (including flag aliasing).
use geocpu::{Cpu, Kernel, Point, Program};

fn emit(program: &str, origin: Point, dst: usize) {
    let source = Program::assemble(program).unwrap();
    let kernel = Kernel::compile(&source).unwrap();
    let words = kernel.fpga_words(origin).unwrap();
    let mut points = vec![
        [0i32; 3],
        [3000, 4000, 0],
        [3000, 4000, 1],
        [5000, 0, 1],
        [-5000, 5000, 3000],
        [i32::MIN; 3],
        [i32::MAX; 3],
        [i32::MAX, 0, 0],
        [i32::MAX, 1, 0],
    ];
    let mut seed = 0x9fe0_c4cau32;
    for _ in 0..128 {
        points.push(std::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % 14001) as i32 - 7000
        }));
    }
    println!("{} {}", words.len(), points.len());
    for w in words {
        for b in w {
            print!("{b:02x}");
        }
        println!();
    }
    let mut cpu = Cpu::default();
    for local in points {
        let q = Point {
            frame: origin.frame,
            mm: std::array::from_fn(|i| origin.mm[i] + i64::from(local[i])),
        };
        cpu.set_point(0, q).unwrap();
        cpu.run_quiet(&source).unwrap();
        let [x, y, z] = local;
        println!(
            "{x:08x} {y:08x} {z:08x} {}",
            u8::from(cpu.flag(dst).unwrap())
        );
    }
}
fn main() {
    let origin = Point {
        frame: 1,
        mm: [0; 3],
    };
    let clip = include_str!("clip.geo");
    emit(clip, origin, 2);
    emit(
        &format!("{clip}\nGOR F15 F2 F0\nGXOR F15 F15 F1"),
        origin,
        15,
    );
    emit(&format!("{clip}{}", "\nGNOT F2 F2".repeat(12)), origin, 2);
    emit(
        "POINT P2 1 -2147483648 0 0\nRADIUS R2 4294967295\nGWITHIN F0 P0 P2 R2",
        origin,
        0,
    );
    emit(
        "POINT P3 1 80000003000 -70000000000 0\nRADIUS R2 4000\nGWITHIN F0 P0 P3 R2",
        Point {
            frame: 1,
            mm: [80000000000, -70000000000, 0],
        },
        0,
    );
    // Hand-written fault cases cannot be emitted by the compiler.
    for header in [0xff000000u32, 0x1d000000, 0x15100000, 0x20000001] {
        println!("1 1\n{header:08x}{:056x}\n0 0 0 2", 0);
    }
    println!("1 1\n1000000000000001{:048x}\n0 0 0 2", 0); // inverted box
    println!("17 1");
    for _ in 0..17 {
        println!("15000000{:056x}", 0);
    }
    println!("0 0 0 2");
}
