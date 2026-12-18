//! Measure packing, a compiler-vectorizable Rust loop and a compiled GeoCPU plan.
mod bench;
use bench::{CENTER, ROUNDS};
use geocpu::{BatchPlan, GeoAlu, PointBlock, Program};
use std::hint::black_box;
use std::time::Instant;

#[inline(never)]
fn direct([x, y, z]: [&[i32]; 3], c: [i32; 3], out: &mut [f64]) {
    let n = out.len();
    let (x, y, z) = (&x[..n], &y[..n], &z[..n]);
    for i in 0..n {
        let dx = f64::from(x[i]) - f64::from(c[0]);
        let dy = f64::from(y[i]) - f64::from(c[1]);
        let dz = f64::from(z[i]) - f64::from(c[2]);
        out[i] = (dx * dx + dy * dy + dz * dz).sqrt() / 1000.0;
    }
}

fn main() {
    let n = bench::count();
    let input = bench::points(n);
    let mut block = PointBlock::with_capacity(CENTER, n);
    let mut packing = [0.0; ROUNDS];
    for round in 0..=ROUNDS {
        let start = Instant::now();
        block.clear(CENTER);
        for &p in black_box(&input) {
            block.push(p).unwrap();
        }
        black_box(&block);
        if round > 0 {
            packing[round - 1] = start.elapsed().as_secs_f64() * 1000.0;
        }
    }
    bench::report("pack reusable PointBlock", &mut packing);
    let [x, y, z] = CENTER.mm;
    let program = Program::assemble(&format!("POINT P1 1 {x} {y} {z}\nGDIST D0 P0 P1")).unwrap();
    let plan = BatchPlan::compile(&program).unwrap();
    let reference: Vec<_> = input
        .iter()
        .map(|&p| GeoAlu::distance(p, CENTER).unwrap().0)
        .collect();
    drop(input);
    let mut raw = vec![0.0; n];
    let mut batch = vec![0.0; n];
    let mut times = [[0.0; ROUNDS]; 2];
    for round in 0..=ROUNDS {
        for k in 0..2 {
            let path = (round + k) % 2;
            let ms = if path == 0 {
                bench::timed(&mut raw, |out| {
                    direct(black_box(block.columns()), black_box([0; 3]), out)
                })
            } else {
                bench::timed(&mut batch, |out| {
                    black_box(&plan)
                        .distances_into(black_box(&block), out)
                        .unwrap()
                })
            };
            if round > 0 {
                times[path][round - 1] = ms;
            }
        }
        assert!(batch == raw);
    }
    bench::verify(&batch, &reference);
    bench::report("direct Rust, packed columns", &mut times[0]);
    bench::report("GeoCPU batch", &mut times[1]);
}
