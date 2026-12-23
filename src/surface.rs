//! Local orthogonal regression over distinct GeoRAM addresses.
use crate::{alu::same, GeoAlu, GeoRam, Metres, Normal, Point, Radius, Res};

/// A least-squares plane through the centroid. Coordinates stay relative to
/// an integer origin so millimetre details survive large frame translations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneFit {
    pub normal: Normal,
    pub rms: Metres,
    origin: Point,
    center_mm: [f64; 3],
    support_squared: f64,
}

impl PlaneFit {
    /// Height in millimetres relative to the supplied point, at its XY.
    pub fn elevation_delta_mm(&self, point: Point) -> Res<Option<f64>> {
        same(self.origin.frame, point.frame)?;
        let n = self.normal.xyz();
        Ok((n[2] != 0.0).then(|| -projection(self.origin, self.center_mm, n, point) / n[2]))
    }

    /// Perpendicular distance from a position to the fitted plane.
    pub fn distance(&self, point: Point) -> Res<Metres> {
        same(self.origin.frame, point.frame)?;
        Ok(Metres(
            projection(self.origin, self.center_mm, self.normal.xyz(), point).abs() / 1000.0,
        ))
    }

    // Do not extend a local label beyond the sphere enclosing its samples.
    pub(crate) fn in_support(&self, point: Point) -> bool {
        radius_squared(local(self.origin, point), self.center_mm) <= self.support_squared
    }
}

fn radius_squared(v: [f64; 3], center: [f64; 3]) -> f64 {
    (0..3).map(|i| (v[i] - center[i]).powi(2)).sum()
}

fn local(origin: Point, point: Point) -> [f64; 3] {
    std::array::from_fn(|i| (i128::from(point.mm[i]) - i128::from(origin.mm[i])) as f64)
}

fn projection(origin: Point, center: [f64; 3], normal: [f64; 3], point: Point) -> f64 {
    let v = local(origin, point);
    let dot: f64 = (0..3).map(|i| (v[i] - center[i]) * normal[i]).sum();
    // Suppress roundoff on a perfect tilted plane, even at zero tolerance.
    // Cap the allowance at 1e-9 mm so wide spans cannot hide real residuals.
    let scale = v
        .into_iter()
        .chain(center)
        .map(f64::abs)
        .fold(0.0, f64::max);
    if dot.abs() <= (32.0 * f64::EPSILON * scale).min(1e-9) {
        0.0
    } else {
        dot
    }
}

impl GeoAlu {
    /// Least-squares fit with equal weight per observation. Fewer than three
    /// observations or mixed frames are errors. No identifiable normal
    /// (e.g. a line or an isotropic cloud) returns Ok(None).
    pub fn fit_plane(points: &[Point]) -> Res<Option<PlaneFit>> {
        if points.len() < 3 {
            return Err("a plane fit needs at least 3 points".into());
        }
        let origin = points[0];
        let count = points.len() as f64;
        let mut sum = [0i128; 3];
        for p in points {
            same(origin.frame, p.frame)?;
            for (s, x) in sum.iter_mut().zip(p.mm) {
                *s += i128::from(x);
            }
        }
        // Subtract the origin in i128 before converting even the centroid.
        let center_mm = std::array::from_fn(|i| {
            (sum[i] - points.len() as i128 * i128::from(origin.mm[i])) as f64 / count
        });
        let mut scatter = [[0.0; 3]; 3];
        let mut support_squared = 0.0_f64;
        for &p in points {
            let v = local(origin, p);
            support_squared = support_squared.max(radius_squared(v, center_mm));
            for i in 0..3 {
                for j in i..3 {
                    scatter[i][j] += (v[i] - center_mm[i]) * (v[j] - center_mm[j]);
                    scatter[j][i] = scatter[i][j];
                }
            }
        }
        let Some(xyz) = smallest_axis(scatter) else {
            return Ok(None);
        };
        // Recompute the residual directly. The smallest eigenvalue can lose
        // significant digits for a nearly perfect plane.
        let residual: f64 = points
            .iter()
            .map(|&p| projection(origin, center_mm, xyz, p).powi(2))
            .sum();
        Ok(Some(PlaneFit {
            normal: Normal::from_unit(origin.frame, xyz),
            rms: Metres((residual / count).sqrt() / 1000.0),
            origin,
            center_mm,
            support_squared,
        }))
    }

    /// Inclusive threshold for a plane fit's RMS distance.
    pub fn planar(rms: Metres, tolerance: Radius) -> bool {
        rms.0 >= 0.0 && rms.0 <= f64::from(tolerance.0) / 1000.0
    }
}

impl GeoRam {
    /// Fit exactly k nearest keys, including the query itself when stored.
    pub fn fit_plane(&mut self, query: Point, k: usize) -> Res<Option<PlaneFit>> {
        if k < 3 {
            return Err("a plane fit needs at least 3 neighbours".into());
        }
        let keys = self.nearest_k(query, k)?;
        if keys.len() != k {
            return Err(format!(
                "plane fit requires {k} addresses, found {}",
                keys.len()
            ));
        }
        GeoAlu::fit_plane(&keys)
    }
}

// Jacobi rotations for a symmetric 3x3 matrix. Columns of v start as the
// coordinate axes and accumulate the same rotations as the scatter matrix.
fn smallest_axis(mut a: [[f64; 3]; 3]) -> Option<[f64; 3]> {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let scale = a[0][0] + a[1][1] + a[2][2];
    let off = |a: &[[f64; 3]; 3]| {
        [(0, 1), (0, 2), (1, 2)]
            .into_iter()
            .max_by(|&(i, j), &(k, l)| a[i][j].abs().total_cmp(&a[k][l].abs()))
            .unwrap()
    };
    for _ in 0..32 {
        let (p, q) = off(&a);
        let (pp, pq, qq) = (a[p][p], a[p][q], a[q][q]);
        if pq.abs() <= 4.0 * f64::EPSILON * scale {
            break;
        }
        let (s, c) = (0.5 * (2.0 * pq).atan2(qq - pp)).sin_cos();
        let rotate = |x: f64, y: f64| (c * x - s * y, s * x + c * y);
        let r = 3 - p - q;
        (a[r][p], a[r][q]) = rotate(a[r][p], a[r][q]);
        a[p][r] = a[r][p];
        a[q][r] = a[r][q];
        a[p][p] = c * c * pp - 2.0 * s * c * pq + s * s * qq;
        a[q][q] = s * s * pp + 2.0 * s * c * pq + c * c * qq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
        for row in &mut v {
            (row[p], row[q]) = rotate(row[p], row[q]);
        }
    }
    let mut order = [0, 1, 2];
    order.sort_unstable_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    let [first, second, _] = order;
    if a[second][second] - a[first][first] <= 1e-12 * scale {
        return None;
    }
    // Point upward. For vertical planes choose the positive X, then Y side.
    let mut n = v.map(|row| row[first]);
    for x in &mut n {
        if x.abs() <= 32.0 * f64::EPSILON {
            *x = 0.0;
        }
    }
    let sign = [n[2], n[0], n[1]].into_iter().find(|&x| x != 0.0)?.signum();
    let length = n[0].hypot(n[1]).hypot(n[2]);
    Some(n.map(|x| if x == 0.0 { 0.0 } else { sign * x / length }))
}
