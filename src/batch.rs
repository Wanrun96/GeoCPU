//! Hoist invariant operands out of a one-point program. A block binds P0 to
//! each point in order. Tile coordinates retain a full-width common origin.
use crate::{
    alu::same,
    program::{Op, ISA},
    Bounds, Cpu, GeoAlu, Point, Program, Radius, Res,
};

/// One frame, with signed 32-bit millimetre offsets from a 64-bit origin.
/// A block can be reused with any number of query plans.
#[derive(Debug)]
pub struct PointBlock {
    origin: Point,
    xyz: [Vec<i32>; 3],
}

impl PointBlock {
    pub fn new(origin: Point) -> Self {
        Self::with_capacity(origin, 0)
    }
    pub fn with_capacity(origin: Point, capacity: usize) -> Self {
        Self {
            origin,
            xyz: std::array::from_fn(|_| Vec::with_capacity(capacity)),
        }
    }
    pub fn origin(&self) -> Point {
        self.origin
    }
    pub fn len(&self) -> usize {
        self.xyz[0].len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn clear(&mut self, origin: Point) {
        for column in &mut self.xyz {
            column.clear()
        }
        self.origin = origin;
    }
    pub fn columns(&self) -> [&[i32]; 3] {
        self.xyz.each_ref().map(Vec::as_slice)
    }
    pub fn point(&self, index: usize) -> Option<Point> {
        (index < self.len()).then(|| Point {
            frame: self.origin.frame,
            mm: std::array::from_fn(|i| self.origin.mm[i] + i64::from(self.xyz[i][index])),
        })
    }
    pub fn push(&mut self, point: Point) -> Res<()> {
        same(point.frame, self.origin.frame)?;
        let local = offsets(self.origin, point).ok_or("point outside block: start a new origin")?;
        for (c, v) in self.xyz.iter_mut().zip(local) {
            c.push(v);
        }
        Ok(())
    }
}

fn offsets(origin: Point, p: Point) -> Option<[i32; 3]> {
    let mut local = [0; 3];
    for (i, x) in local.iter_mut().enumerate() {
        *x = i32::try_from(i128::from(p.mm[i]) - i128::from(origin.mm[i])).ok()?;
    }
    Some(local)
}

/// A restricted, checked compilation target. It never silently skips control
/// flow, memory writes or another result-producing instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchPlan {
    Distance(Point),
    Within(Point, Radius),
    Inside(Bounds),
}

#[derive(Debug, PartialEq)]
pub enum BatchOutput {
    Metres(Vec<f64>),
    Mask(Vec<u8>),
}

impl BatchPlan {
    /// Accept POINT / RADIUS / GBOUND setup and one final spatial operation.
    pub fn compile(program: &Program) -> Res<Self> {
        let (&last, setup) = program.words().split_last().ok_or("empty batch program")?;
        let mut cpu = Cpu::default();
        for (pc, &word) in setup.iter().enumerate() {
            let (op, name, _) = ISA[word[0] as usize];
            if !matches!(op, Op::Point | Op::Radius | Op::Bound)
                || (op == Op::Point && word[1] == 0)
            {
                return Err(format!(
                    "line {}: invalid batch setup {name}, P0 is reserved for input",
                    program.line(pc)
                ));
            }
            cpu.execute(word, program)
                .map_err(|e| format!("line {}: {e}", program.line(pc)))?;
        }
        let [code, _, x, packed] = last.map(usize::from);
        let y = packed & 15;
        let z = packed >> 4;
        let error = |s: &str| format!("line {}: {s}", program.line(setup.len()));
        let center = || {
            cpu.point(y)
                .ok_or_else(|| error("define a constant center in P1..P15"))
        };
        match ISA[code].0 {
            Op::Dist if x == 0 => Ok(Self::Distance(center()?)),
            Op::Within if x == 0 => Ok(Self::Within(
                center()?,
                cpu.radius(z).ok_or_else(|| error("uninitialized radius"))?,
            )),
            Op::Inside if x == 0 => Ok(Self::Inside(
                cpu.bounds(y).ok_or_else(|| error("uninitialized box"))?,
            )),
            _ => Err(error(
                "expected GDIST, GWITHIN or GINSIDE with P0 as first input",
            )),
        }
    }

    pub fn frame(&self) -> u32 {
        match self {
            Self::Distance(p) | Self::Within(p, _) => p.frame,
            Self::Inside(b) => b.frame,
        }
    }

    pub fn run(&self, points: &PointBlock) -> Res<BatchOutput> {
        match self {
            Self::Distance(_) => {
                let mut out = vec![0.0; points.len()];
                self.distances_into(points, &mut out)?;
                Ok(BatchOutput::Metres(out))
            }
            _ => {
                let mut out = vec![0; points.len()];
                self.mask_into(points, &mut out)?;
                Ok(BatchOutput::Mask(out))
            }
        }
    }

    fn validate(&self, points: &PointBlock, len: usize) -> Res<()> {
        same(self.frame(), points.origin.frame)?;
        if len != points.len() {
            return Err("output length differs from block length".into());
        }
        Ok(())
    }

    /// The local squared norm uses f64 sqrt rather than two scalar hypot calls.
    pub fn distances_into(&self, points: &PointBlock, out: &mut [f64]) -> Res<()> {
        self.validate(points, out.len())?;
        let Self::Distance(center) = *self else {
            return Err("expected distance plan".into());
        };
        if let Some(c) = offsets(points.origin, center) {
            distances(points.columns(), c, out);
        } else {
            // Conversion of a distant origin to f64 must not erase a small delta.
            for (i, item) in out.iter_mut().enumerate() {
                *item = GeoAlu::distance(points.point(i).unwrap(), center)?.0;
            }
        }
        Ok(())
    }

    pub fn mask_into(&self, points: &PointBlock, out: &mut [u8]) -> Res<()> {
        self.validate(points, out.len())?;
        match *self {
            Self::Inside(b) => {
                let mut lo = [0; 3];
                let mut hi = [0; 3];
                for i in 0..3 {
                    let origin = i128::from(points.origin.mm[i]);
                    let min = (i128::from(b.min_mm[i]) - origin).max(i128::from(i32::MIN));
                    let max = (i128::from(b.max_mm[i]) - origin).min(i128::from(i32::MAX));
                    if min > max {
                        out.fill(0);
                        return Ok(());
                    }
                    lo[i] = min as i32;
                    hi[i] = max as i32;
                }
                inside(points.columns(), lo, hi, out);
            }
            Self::Within(center, radius) => {
                // Local differences fit in 32 significant bits. Up through 2^26 mm,
                // all squared sums through r^2+1 are exact integers in binary64.
                // Larger positive sums cannot round down across this threshold.
                if let (Some(c), true) = (offsets(points.origin, center), radius.0 <= 1 << 26) {
                    within(points.columns(), c, radius.0, out);
                } else {
                    for (i, item) in out.iter_mut().enumerate() {
                        *item = u8::from(GeoAlu::within(points.point(i).unwrap(), center, radius)?);
                    }
                }
            }
            Self::Distance(_) => return Err("expected mask plan".into()),
        }
        Ok(())
    }
}

use wide::{f64x4, i32x4};

// Convert before subtracting. A signed 32-bit lane cannot hold the full
// difference between the two extremes of the tile.
#[inline(always)]
fn norm4(cols: [&[i32]; 3], i: usize, center: [i32; 3]) -> f64x4 {
    let [x, y, z] = std::array::from_fn(|j| {
        let packed = i32x4::new(cols[j][i..i + 4].try_into().unwrap());
        f64x4::from(packed) - f64x4::splat(center[j] as f64)
    });
    x * x + y * y + z * z
}

#[inline(always)]
fn norm2(x: i32, y: i32, z: i32, center: [i32; 3]) -> f64 {
    let dx = f64::from(x) - f64::from(center[0]);
    let dy = f64::from(y) - f64::from(center[1]);
    let dz = f64::from(z) - f64::from(center[2]);
    dx * dx + dy * dy + dz * dz
}

#[inline(never)]
fn distances([x, y, z]: [&[i32]; 3], center: [i32; 3], out: &mut [f64]) {
    let n = out.len();
    let (x, y, z) = (&x[..n], &y[..n], &z[..n]);
    let tail = n / 4 * 4;
    for (i, d) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let result = norm4([x, y, z], i * 4, center).sqrt() / f64x4::splat(1000.);
        d.copy_from_slice(&result.to_array());
    }
    for i in tail..n {
        out[i] = norm2(x[i], y[i], z[i], center).sqrt() / 1000.0;
    }
}

#[inline(never)]
fn within([x, y, z]: [&[i32]; 3], center: [i32; 3], radius: u32, out: &mut [u8]) {
    let r2 = f64::from(radius) * f64::from(radius);
    let n = out.len();
    let (x, y, z) = (&x[..n], &y[..n], &z[..n]);
    let tail = n / 4 * 4;
    for (i, m) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let bits = norm4([x, y, z], i * 4, center)
            .simd_le(f64x4::splat(r2))
            .to_bitmask();
        for (j, hit) in m.iter_mut().enumerate() {
            *hit = ((bits >> j) & 1) as u8;
        }
    }
    for i in tail..n {
        out[i] = u8::from(norm2(x[i], y[i], z[i], center) <= r2);
    }
}

#[inline(never)]
fn inside([x, y, z]: [&[i32]; 3], lo: [i32; 3], hi: [i32; 3], out: &mut [u8]) {
    let n = out.len();
    let (x, y, z) = (&x[..n], &y[..n], &z[..n]);
    for i in 0..n {
        out[i] = u8::from(
            (x[i] >= lo[0])
                & (x[i] <= hi[0])
                & (y[i] >= lo[1])
                & (y[i] <= hi[1])
                & (z[i] >= lo[2])
                & (z[i] <= hi[2]),
        );
    }
}
