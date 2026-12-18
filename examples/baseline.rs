//! Also builds against GeoCPU 0.2. Copy this file and bench/ to that checkout.
mod bench;
use bench::{CENTER, ROUNDS};
use geocpu::{Cpu, GeoAlu, Program};
use std::hint::black_box;

fn main() {
    let n = bench::count();
    let points = bench::points(n);
    let center = black_box(CENTER);
    let program = Program::assemble("GDIST D0 P0 P1").unwrap();
    let mut cpu = Cpu::default();
    cpu.set_point(1, center).unwrap();
    let mut reference = vec![0.0; n];
    let mut interpreted = vec![0.0; n];
    let mut direct = vec![0.0; n];
    let mut times = [[0.0; ROUNDS]; 3];
    for round in 0..=ROUNDS {
        for k in 0..3 {
            let path = (k + round) % 3;
            let ms = match path {
                0 => bench::timed(&mut reference, |out| {
                    for (&p, d) in black_box(&points).iter().zip(out) {
                        *d = GeoAlu::distance(p, center).unwrap().0;
                    }
                }),
                1 => bench::timed(&mut interpreted, |out| {
                    for (&p, d) in black_box(&points).iter().zip(out) {
                        cpu.set_point(0, p).unwrap();
                        cpu.run_quiet(&program).unwrap();
                        *d = cpu.distance(0).unwrap().0;
                    }
                }),
                _ => bench::timed(&mut direct, |out| {
                    // This synthetic domain fits i64 differences in one known frame.
                    for (p, d) in black_box(&points).iter().zip(out) {
                        let [x, y, z] = std::array::from_fn(|j| (p.mm[j] - center.mm[j]) as f64);
                        *d = (x * x + y * y + z * z).sqrt() / 1000.0;
                    }
                }),
            };
            if round > 0 {
                times[path][round - 1] = ms;
            }
        }
        assert!(reference == interpreted);
    }
    bench::verify(&direct, &reference);
    for (name, data) in ["GeoAlu", "scalar VM", "direct Rust, Point records"]
        .iter()
        .zip(&mut times)
    {
        bench::report(name, data);
    }
}
