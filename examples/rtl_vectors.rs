//! Generate streaming test vectors using the scalar Rust ALU as the oracle.
use geocpu::{GeoAlu, Point, Radius};

fn point(xyz: [i32; 3]) -> Point {
    Point {
        frame: 7,
        mm: xyz.map(i64::from),
    }
}

fn emit(op: u8, p: [i32; 3], a: [i32; 3], b: [i32; 3], r: u32) {
    // The hardware accepts canonical boxes only.
    let result = match op {
        0x10 if (0..3).all(|i| a[i] <= b[i]) => {
            let bounds = GeoAlu::bounds(point(a), point(b)).unwrap();
            u8::from(GeoAlu::inside(point(p), bounds).unwrap())
        }
        0x15 => u8::from(GeoAlu::within(point(p), point(a), Radius(r)).unwrap()),
        _ => 2,
    };
    print!("{op:02x}");
    for v in p.into_iter().chain(a).chain(b) {
        print!(" {v:08x}");
    }
    println!(" {r:08x} {result:x}");
}

fn main() {
    let (lo, hi) = (i32::MIN, i32::MAX);
    emit(0x15, [0; 3], [0; 3], [0; 3], 0);
    emit(0x15, [1, 0, 0], [0; 3], [0; 3], 0);
    emit(0x15, [3000, 4000, 0], [0; 3], [0; 3], 5000);
    emit(0x15, [3000, 4000, 1], [0; 3], [0; 3], 5000);
    emit(0x15, [lo, 0, 0], [hi, 0, 0], [0; 3], u32::MAX);
    emit(0x15, [hi, 1, 0], [lo, 0, 0], [0; 3], u32::MAX);
    emit(0x15, [lo; 3], [hi; 3], [0; 3], u32::MAX);
    emit(0x10, [lo, 0, hi], [lo; 3], [hi; 3], 0);
    emit(0x10, [-7; 3], [-7; 3], [-7; 3], 0);
    emit(0x10, [0; 3], [1; 3], [0; 3], 0);
    emit(0xff, [0; 3], [0; 3], [0; 3], 0);
    let mut s = 0x9e3779b9_u32;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s as i32
    };
    for _ in 0..2048 {
        let p = std::array::from_fn(|_| next());
        let a: [i32; 3] = std::array::from_fn(|_| next());
        let b: [i32; 3] = std::array::from_fn(|_| next());
        emit(0x15, p, a, b, next() as u32);
        emit(
            0x10,
            p,
            std::array::from_fn(|i| a[i].min(b[i])),
            std::array::from_fn(|i| a[i].max(b[i])),
            0,
        );
    }
}
