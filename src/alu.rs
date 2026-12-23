//! The ALU has no knowledge of the assembler, memory layout or register file.
use crate::Res;

/// An exact address in a caller-defined Cartesian frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub frame: u32,
    pub mm: [i64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vector {
    pub frame: u32,
    pub mm: [i64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metres(pub f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Degrees(pub f64);

/// Radius in unsigned whole millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radius(pub u32);

/// Oriented area. A cross product cannot be used as a displacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AreaVector {
    pub frame: u32,
    pub mm2: [i128; 3],
}

/// Unit normal with the orientation determined by the order of the inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normal {
    frame: u32,
    xyz: [f64; 3],
}

impl Normal {
    pub(crate) fn from_unit(frame: u32, xyz: [f64; 3]) -> Self {
        Self { frame, xyz }
    }

    pub fn frame(self) -> u32 {
        self.frame
    }
    pub fn xyz(self) -> [f64; 3] {
        self.xyz
    }
}

/// Closed axis-aligned box. Zero width is valid along any axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub frame: u32,
    pub min_mm: [i64; 3],
    pub max_mm: [i64; 3],
}

pub(crate) fn same(a: u32, b: u32) -> Res<()> {
    if a == b {
        Ok(())
    } else {
        Err(format!("frame mismatch {a} vs {b}"))
    }
}

fn checked(a: [i64; 3], b: [i64; 3], op: fn(i64, i64) -> Option<i64>) -> Res<[i64; 3]> {
    let mut result = [0; 3];
    for i in 0..3 {
        result[i] = op(a[i], b[i]).ok_or("coordinate overflow")?;
    }
    Ok(result)
}

fn difference(start: Point, end: Point) -> Res<[f64; 3]> {
    same(start.frame, end.frame)?;
    // Subtract before conversion to retain small offsets at large origins.
    Ok(std::array::from_fn(|i| {
        (i128::from(end.mm[i]) - i128::from(start.mm[i])) as f64
    }))
}

fn length([x, y, z]: [f64; 3]) -> f64 {
    x.hypot(y).hypot(z)
}

/// Stateless geometry operations shared by the VM and direct Rust callers.
pub struct GeoAlu;

impl GeoAlu {
    pub fn delta(start: Point, end: Point) -> Res<Vector> {
        same(start.frame, end.frame)?;
        Ok(Vector {
            frame: start.frame,
            mm: checked(end.mm, start.mm, i64::checked_sub)?,
        })
    }

    pub fn translate(p: Point, v: Vector) -> Res<Point> {
        same(p.frame, v.frame)?;
        Ok(Point {
            frame: p.frame,
            mm: checked(p.mm, v.mm, i64::checked_add)?,
        })
    }

    pub fn distance(a: Point, b: Point) -> Res<Metres> {
        Ok(Metres(length(difference(a, b)?) / 1000.0))
    }

    /// Closed sphere. Integer comparison avoids a square root on the boundary.
    pub fn within(p: Point, center: Point, radius: Radius) -> Res<bool> {
        same(p.frame, center.frame)?;
        let r = u128::from(radius.0);
        Ok(squared_distance(p, center) <= (0, r * r))
    }

    /// Nearest millimetre, with exact half-millimetres rounded away from zero.
    pub fn midpoint(a: Point, b: Point) -> Res<Point> {
        same(a.frame, b.frame)?;
        let mm = std::array::from_fn(|i| {
            let sum = i128::from(a.mm[i]) + i128::from(b.mm[i]);
            ((sum + sum.signum()) / 2) as i64
        });
        Ok(Point { frame: a.frame, mm })
    }

    /// Each determinant of two i64 pairs has magnitude at most 2^127 - 2^63.
    pub fn cross(a: Vector, b: Vector) -> Res<AreaVector> {
        same(a.frame, b.frame)?;
        let [x, y, z] = a.mm.map(i128::from);
        let [u, v, w] = b.mm.map(i128::from);
        Ok(AreaVector {
            frame: a.frame,
            mm2: [y * w - z * v, z * u - x * w, x * v - y * u],
        })
    }

    /// Unsigned angle in `[0, 180]` degrees. atan2 retains small angles near collinearity.
    pub fn angle(a: Vector, b: Vector) -> Res<Degrees> {
        let c = Self::cross(a, b)?;
        if a.mm == [0; 3] || b.mm == [0; 3] {
            return Err("angle requires two nonzero vectors".into());
        }
        let dot =
            a.mm.into_iter()
                .zip(b.mm)
                .map(|(x, y)| (x as f64) * (y as f64))
                .sum::<f64>();
        Ok(Degrees(
            length(c.mm2.map(|x| x as f64)).atan2(dot).to_degrees(),
        ))
    }

    pub fn normal(c: AreaVector) -> Res<Normal> {
        let xyz = c.mm2.map(|v| v as f64);
        let norm = length(xyz);
        if norm == 0.0 {
            return Err("undefined normal: zero area or collinear points".into());
        }
        Ok(Normal {
            frame: c.frame,
            xyz: xyz.map(|v| v / norm),
        })
    }

    /// Ordered triangle, equivalent to two DELTAs, GCROSS and GNORMAL.
    pub fn plane(a: Point, b: Point, c: Point) -> Res<Normal> {
        Self::normal(Self::cross(Self::delta(a, b)?, Self::delta(a, c)?)?)
    }

    /// Plane inclination, invariant under reversal of the normal.
    pub fn slope(normal: Normal) -> Degrees {
        let [x, y, z] = normal.xyz;
        Degrees(x.hypot(y).atan2(z.abs()).to_degrees())
    }

    /// Signed inclination from start to end, in `[-90, 90]` degrees.
    pub fn inclination(start: Point, end: Point) -> Res<Degrees> {
        let [x, y, z] = difference(start, end)?;
        if x == 0.0 && y == 0.0 && z == 0.0 {
            return Err("undefined inclination: coincident points".into());
        }
        Ok(Degrees(z.atan2(x.hypot(y)).to_degrees()))
    }

    /// Downhill azimuth in an east/north/up frame, clockwise from north.
    pub fn aspect(normal: Normal) -> Res<Degrees> {
        let [x, y, z] = normal.xyz;
        if x == 0.0 && y == 0.0 {
            return Err("undefined aspect: horizontal plane".into());
        }
        if z == 0.0 {
            return Err("undefined aspect: vertical plane".into());
        }
        // Project the upward normal. Its horizontal component points downhill.
        let up = z.signum();
        let azimuth = (up * x).atan2(up * y).to_degrees().rem_euclid(360.0);
        // rem_euclid can round a tiny negative azimuth to exactly 360.
        Ok(Degrees(if azimuth == 360.0 || azimuth == 0.0 {
            0.0
        } else {
            azimuth
        }))
    }

    pub fn bounds(a: Point, b: Point) -> Res<Bounds> {
        same(a.frame, b.frame)?;
        Ok(Bounds {
            frame: a.frame,
            min_mm: std::array::from_fn(|i| a.mm[i].min(b.mm[i])),
            max_mm: std::array::from_fn(|i| a.mm[i].max(b.mm[i])),
        })
    }

    pub fn inside(p: Point, bounds: Bounds) -> Res<bool> {
        same(p.frame, bounds.frame)?;
        Ok((0..3).all(|i| (bounds.min_mm[i]..=bounds.max_mm[i]).contains(&p.mm[i])))
    }

    /// Find a same-frame candidate by exact squared distance. Ties use XYZ order.
    /// The caller can supply a prefiltered iterator over memory addresses.
    pub fn nearest(query: Point, candidates: impl IntoIterator<Item = Point>) -> Res<Point> {
        candidates
            .into_iter()
            .filter(|p| p.frame == query.frame)
            .min_by_key(|&p| (squared_distance(query, p), p))
            .ok_or_else(|| format!("no stored address in frame {}", query.frame))
    }

    /// Right-handed axis-angle rotation of a displacement on the millimetre grid.
    pub fn rotate(v: Vector, axis: Vector, angle: Degrees) -> Res<Vector> {
        same(v.frame, axis.frame)?;
        if axis.mm == [0; 3] {
            return Err("rotation requires a nonzero axis".into());
        }
        if !angle.0.is_finite() {
            return Err("non-finite angle".into());
        }
        let degrees = angle.0 % 360.0;
        if degrees == 0.0 {
            return Ok(v);
        }
        if degrees % 90.0 == 0.0 && axis.mm.iter().filter(|&&q| q != 0).count() == 1 {
            let k = axis.mm.iter().position(|&q| q != 0).unwrap();
            let turns = ((degrees / 90.0) as i32 * axis.mm[k].signum() as i32).rem_euclid(4);
            let mut xyz = v.mm.map(i128::from);
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            // Intermediate negation of i64::MIN may fit again after the last turn.
            for _ in 0..turns {
                (xyz[i], xyz[j]) = (-xyz[j], xyz[i]);
            }
            let mut mm = [0; 3];
            for i in 0..3 {
                mm[i] = i64::try_from(xyz[i]).map_err(|_| "coordinate overflow")?;
            }
            return Ok(Vector { frame: v.frame, mm });
        }

        // Rodrigues' formula. General rotations use f64 and round only at output.
        let axis = axis.mm.map(|v| v as f64);
        let norm = length(axis);
        let n = axis.map(|x| x / norm);
        let input = v.mm.map(|x| x as f64);
        let dot = (0..3).map(|i| n[i] * input[i]).sum::<f64>();
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut mm = [0; 3];
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let cross = n[j] * input[k] - n[k] * input[j];
            let x = (cos * input[i] + sin * cross + (1.0 - cos) * dot * n[i]).round();
            // The f64 representation of i64::MAX is 2^63, already out of range.
            if !((i64::MIN as f64)..-(i64::MIN as f64)).contains(&x) {
                return Err("coordinate overflow".into());
            }
            mm[i] = x as i64;
        }
        Ok(Vector { frame: v.frame, mm })
    }
}

// One difference fits u64, but three squares need up to 130 bits.
// The carry and low word compare lexicographically without f64 rounding.
pub(crate) fn squared_distance(a: Point, b: Point) -> (u8, u128) {
    let (mut carry, mut low) = (0u8, 0u128);
    for i in 0..3 {
        let d = u128::from(a.mm[i].abs_diff(b.mm[i]));
        let (new, overflow) = low.overflowing_add(d * d);
        carry += u8::from(overflow);
        low = new;
    }
    (carry, low)
}
