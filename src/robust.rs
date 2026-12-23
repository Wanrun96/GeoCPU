//! Deterministic plane sampling. All membership tests use orthogonal distance.
use crate::{alu::same, GeoAlu, GeoRam, PlaneFit, Point, Radius, Res};

#[derive(Debug, Clone, PartialEq)]
pub struct Consensus {
    pub plane: PlaneFit,
    /// Indices in the caller's original slice.
    pub inliers: Vec<usize>,
}

impl GeoAlu {
    /// Fit a plane with RANSAC, followed by orthogonal least squares on its
    /// supporters. A line or a fit that does not stabilize returns None.
    pub fn ransac(points: &[Point], tolerance: Radius) -> Res<Option<Consensus>> {
        consensus(points, tolerance, None)
    }
}

fn consensus(points: &[Point], tolerance: Radius, anchor: Option<Point>) -> Res<Option<Consensus>> {
    let n = points.len();
    if n < 3 {
        return Err("RANSAC needs at least 3 points".into());
    }
    for p in points {
        same(points[0].frame, p.frame)?;
    }
    let eps = f64::from(tolerance.0) / 1000.;
    let mut best = Vec::new();
    let mut best_error = f64::INFINITY;
    let mut trial = Vec::new();
    let mut sample = |i: usize, j: usize, k: usize| -> Res<()> {
        let Some(fit) = GeoAlu::fit_plane(&[points[i], points[j], points[k]])? else {
            return Ok(());
        };
        if let Some(q) = anchor {
            if fit.distance(q)?.0 > eps {
                return Ok(());
            }
        }
        trial.clear();
        let mut error = 0.;
        for (index, &p) in points.iter().enumerate() {
            let d = fit.distance(p)?.0;
            if d <= eps {
                trial.push(index);
                error += d * d;
            }
        }
        if trial.len() > best.len() || (trial.len() == best.len() && error < best_error) {
            std::mem::swap(&mut best, &mut trial);
            best_error = error;
        }
        Ok(())
    };
    if n <= 9 {
        for i in 0..n - 2 {
            for j in i + 1..n - 1 {
                for k in j + 1..n {
                    sample(i, j, k)?;
                }
            }
        }
    } else {
        // Reproducible across runs, thread counts and platforms. In local
        // searches the first neighbour is frequently the query itself.
        let mut state = 0x4ab1_9f8c_756d_3201u64;
        let mut draw = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        for round in 0..64 {
            let i = if anchor.is_some() && round % 2 == 0 {
                0
            } else {
                draw()
            };
            let (j, k) = (draw(), draw());
            if i != j && j != k && i != k {
                sample(i, j, k)?;
            }
        }
    }
    for _ in 0..8 {
        if best.len() < 3 {
            break;
        }
        let support: Vec<_> = best.iter().map(|&i| points[i]).collect();
        let Some(plane) = GeoAlu::fit_plane(&support)? else {
            break;
        };
        trial.clear();
        for (i, &p) in points.iter().enumerate() {
            if plane.distance(p)?.0 <= eps {
                trial.push(i);
            }
        }
        if trial == best {
            if let Some(q) = anchor {
                if plane.distance(q)?.0 > eps || !plane.in_support(q) {
                    break;
                }
            }
            return Ok(Some(Consensus {
                plane,
                inliers: best,
            }));
        }
        std::mem::swap(&mut trial, &mut best);
    }
    Ok(None)
}

pub(crate) fn adaptive(query: Point, keys: &[Point], tolerance: Radius) -> Res<Option<PlaneFit>> {
    let base = GeoAlu::fit_plane(keys)?;
    let eps = f64::from(tolerance.0) / 1000.;
    let mut count = keys.len();
    loop {
        let local = &keys[..count];
        let fit = if count == keys.len() {
            base
        } else {
            GeoAlu::fit_plane(local)?
        };
        if let Some(f) = fit {
            if f.rms.0 <= eps && f.in_support(query) && f.distance(query)?.0 <= 2. * eps {
                return Ok(Some(f));
            }
        }
        if count >= 5 {
            if let Some(c) = consensus(local, tolerance, Some(query))? {
                if c.inliers.len() >= count.min(4) && c.inliers.len() * 3 >= count * 2 {
                    return Ok(Some(c.plane));
                }
            }
        }
        if count < 12 {
            break;
        }
        count = count.div_ceil(2);
    }
    // Preserve the original residual on failure, so rough and unsupported
    // patches remain visible in reports.
    Ok(base)
}

impl GeoRam {
    /// Prefer the full neighbourhood. Shrink only where a single fit fails.
    pub fn adaptive_plane(
        &mut self,
        query: Point,
        k: usize,
        tolerance: Radius,
    ) -> Res<Option<PlaneFit>> {
        if !(3..=255).contains(&k) {
            return Err("adaptive fit requires K in 3..255".into());
        }
        let keys = self.nearest_k(query, k)?;
        if keys.len() != k {
            return Err(format!(
                "plane fit requires {k} addresses, found {}",
                keys.len()
            ));
        }
        adaptive(query, &keys, tolerance)
    }
}
