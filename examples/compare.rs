//! CPU dispatch overhead on synthetic inputs. Run with cargo run --release --example compare.
use geocpu::{Cpu, GeoAlu, Point, Program};
use std::hint::black_box;
use std::time::Instant;

const ITEMS: usize = 100_000;
const ROUNDS: usize = 11;
const ASSEMBLIES: usize = 1_000;

fn origin(i: i64) -> Point {
    Point {
        frame: 1,
        mm: [1000 * (i % 500), 1000 * (i / 500), 150_000 + i % 2000],
    }
}

fn offset(p: Point, by: [i64; 3]) -> Point {
    Point {
        frame: p.frame,
        mm: std::array::from_fn(|i| p.mm[i] + by[i]),
    }
}

fn timed<const N: usize, T>(
    inputs: &[[Point; N]],
    output: &mut [T],
    op: &mut impl FnMut([Point; N]) -> T,
) -> f64 {
    let start = Instant::now();
    for (&input, slot) in black_box(inputs).iter().zip(output.iter_mut()) {
        *slot = op(input);
    }
    black_box(output);
    start.elapsed().as_secs_f64() * 1e9 / inputs.len() as f64
}

fn compare<const N: usize, T: Copy + Default + PartialEq>(
    label: &str,
    source: &str,
    inputs: &[[Point; N]],
    mut direct: impl FnMut([Point; N]) -> T,
    read: impl Fn(&Cpu) -> T,
) {
    let program = Program::assemble(source).unwrap();
    let mut cpu = Cpu::default();
    let mut interpreted = |points: [Point; N]| {
        for (i, p) in points.into_iter().enumerate() {
            cpu.set_point(i, p).unwrap();
        }
        cpu.run_quiet(&program).unwrap();
        read(&cpu)
    };

    let mut reference = vec![T::default(); inputs.len()];
    let mut observed = vec![T::default(); inputs.len()];
    let mut native_ns = [0.0; ROUNDS];
    let mut vm_ns = [0.0; ROUNDS];
    let mut assembly_ns = [0.0; ROUNDS];

    // Warm both paths and every page of the output buffers before timing.
    timed(inputs, &mut reference, &mut direct);
    timed(inputs, &mut observed, &mut interpreted);
    assert!(reference == observed, "warm-up mismatch");
    for i in 0..ROUNDS {
        let start = Instant::now();
        for _ in 0..ASSEMBLIES {
            black_box(Program::assemble(black_box(source)).unwrap());
        }
        assembly_ns[i] = start.elapsed().as_secs_f64() * 1e9 / ASSEMBLIES as f64;
        if i % 2 == 0 {
            native_ns[i] = timed(inputs, &mut reference, &mut direct);
            vm_ns[i] = timed(inputs, &mut observed, &mut interpreted);
        } else {
            vm_ns[i] = timed(inputs, &mut observed, &mut interpreted);
            native_ns[i] = timed(inputs, &mut reference, &mut direct);
        }
        assert!(reference == observed, "{label} mismatch in round {i}");
    }
    for values in [&mut native_ns, &mut vm_ns, &mut assembly_ns] {
        values.sort_by(f64::total_cmp);
    }
    let med = ROUNDS / 2;
    println!("{label} | {} inputs | all results equal", inputs.len());
    println!(
        "  assemble + drop: {:.1} ns/program (median)",
        assembly_ns[med]
    );
    for (name, data) in [("direct Rust", &native_ns), ("interpreter", &vm_ns)] {
        println!(
            "  {name}: {:.1} ns/item (median), {:.1} to {:.1} (min to max)",
            data[med],
            data[0],
            data[ROUNDS - 1]
        );
    }
    println!(
        "  interpreter / direct: {:.2}x",
        vm_ns[med] / native_ns[med]
    );
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("Debug build. Use --release for timings.");
    }
    println!("{ROUNDS} measured rounds after warm-up, one thread, tracing disabled");
    let pairs: Vec<_> = (0..ITEMS as i64)
        .map(|i| {
            let p = origin(i);
            [
                p,
                offset(p, [i % 7931 - 3900, i % 3347 - 1700, 8000 + i % 6711]),
            ]
        })
        .collect();
    compare(
        "3D distance",
        "GDIST D0 P0 P1",
        &pairs,
        |[a, b]| GeoAlu::distance(a, b).unwrap().0,
        |cpu| cpu.distance(0).unwrap().0,
    );
    drop(pairs);

    let triangles: Vec<_> = (0..ITEMS as i64)
        .map(|i| {
            let p = origin(i);
            [
                p,
                offset(p, [3000 + i % 4500, 0, -500 - i % 3001]),
                offset(p, [0, 4000 + i % 2137, i % 5001 - 2500]),
            ]
        })
        .collect();
    compare(
        "Roof slope and aspect",
        "GNORMAL N0 P0 P1 P2\nGSLOPE A0 N0\nGASPECT A1 N0",
        &triangles,
        |[a, b, c]| {
            let n = GeoAlu::plane(a, b, c).unwrap();
            [GeoAlu::slope(n).0, GeoAlu::aspect(n).unwrap().0]
        },
        |cpu| [cpu.angle(0).unwrap().0, cpu.angle(1).unwrap().0],
    );
}
