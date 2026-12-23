//! Reconstruct connected roof patches from metric, ground-referenced returns.
use crate::{
    alu::same, robust::adaptive, GeoAlu, GeoRam, GroundModel, Metres, PlaneFit, Point, Radius, Res,
    SurfaceClass,
};
use rayon::prelude::*;
use spade::{DelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy)]
pub struct RoofOptions {
    /// Maximum local neighbourhood. Small samples use fewer neighbours.
    pub k: usize,
    pub tolerance: Radius,
    /// Maximum horizontal edge in the triangulation.
    pub gap: Radius,
}
impl Default for RoofOptions {
    fn default() -> Self {
        Self {
            k: 16,
            tolerance: Radius(100),
            gap: Radius(4000),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoofSample {
    pub point: Point,
    pub height: Metres,
}

#[derive(Debug, PartialEq)]
pub struct Survey {
    /// One entry per accepted, distinct XYZ before removing overlapping XY.
    pub candidates: Vec<RoofSample>,
    pub roofs: Vec<Roof>,
}
#[derive(Debug, PartialEq)]
pub struct Roof {
    pub vertices: Vec<RoofSample>,
    /// Counterclockwise indices into vertices.
    pub triangles: Vec<[usize; 3]>,
    /// Zero-based patch ID per triangle.
    pub patches: Vec<usize>,
    pub planes: Vec<PlaneFit>,
    pub seams: Vec<Seam>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeamKind {
    Ridge,
    Valley,
    Crease,
}
#[derive(Debug, PartialEq)]
pub struct Seam {
    pub planes: [usize; 2],
    pub kind: SeamKind,
    /// Analytic intersection clipped to the projection of the shared edge.
    /// Both endpoints are in millimetres relative to the first roof vertex.
    pub ends: [[f64; 3]; 2],
}

impl Survey {
    pub fn reconstruct(points: &[Point], ground: &mut GroundModel, opts: RoofOptions) -> Res<Self> {
        if !(3..=255).contains(&opts.k) || opts.gap.0 == 0 {
            return Err("expected K in 3..255 and a positive gap".into());
        }
        let mut keys = points.to_vec();
        keys.sort_unstable();
        keys.dedup();
        if keys.len() < 3 {
            return Err("need at least three distinct points".into());
        }
        let mut ram = GeoRam::default();
        for &p in &keys {
            same(keys[0].frame, p.frame)?;
            ram.store(p, p)?;
        }
        ram.prepare(keys[0].frame)?;
        let ram = ram.read_frame(keys[0].frame)?;
        let ground = ground.reader(keys[0].frame)?;
        let mut seeds = GeoRam::default();
        let mut seed_planes = BTreeMap::new();
        // A small demonstration may contain just one or two faces. Larger
        // surveys require independent support from nearby low-residual fits.
        let context = keys.len() >= 2 * opts.k;
        let k = if context {
            opts.k
        } else {
            opts.k.min(6).min(keys.len())
        };
        let evaluate = |&point: &Point| -> Res<Option<(RoofSample, Option<PlaneFit>)>> {
            let Some(height) = GroundModel::interpolate(ground, point, Radius(30_000))? else {
                return Ok(None);
            };
            if height.0 < 2.0 {
                return Ok(None);
            }
            let near = ram.nearest_k(point, k)?;
            let Some(fit) = adaptive(point, &near, opts.tolerance)? else {
                return Ok(None);
            };
            if fit.classify(point, Some(height), opts.tolerance)? != SurfaceClass::RoofCandidate {
                return Ok(None);
            }
            let mut seed = None;
            if context {
                if let Some(full) = GeoAlu::fit_plane(&near)? {
                    if full.rms.0 <= 0.035
                        && GeoAlu::slope(full.normal).0 <= 45.0
                        && connected(&near, opts.gap)?
                        && full.classify(point, Some(height), opts.tolerance)?
                            == SurfaceClass::RoofCandidate
                    {
                        seed = Some(full);
                    }
                }
            }
            Ok(Some((RoofSample { point, height }, seed)))
        };
        let raw: Vec<_> = if keys.len() >= 1024 {
            keys.par_iter()
                .with_min_len(256)
                .map(evaluate)
                .collect::<Res<_>>()?
        } else {
            keys.iter().map(evaluate).collect::<Res<_>>()?
        };
        for &(sample, seed) in raw.iter().flatten() {
            if let Some(plane) = seed {
                seeds.store(sample.point, sample.point)?;
                seed_planes.insert(sample.point, plane);
            }
        }
        let mut candidates = Vec::new();
        let mut highest = BTreeMap::new();
        for (v, _) in raw.into_iter().flatten() {
            let p = v.point;
            if context {
                if seed_planes.len() < 4 {
                    continue;
                }
                // Near a building a tree can have plenty of close neighbours
                // but still lie well above or below every supported plane.
                let mut nearby = 0;
                let mut supported = false;
                for key in seeds.nearest_k(p, 16)? {
                    if !GeoAlu::within(p, key, Radius(10_000))? {
                        break;
                    }
                    nearby += 1;
                    supported |= seed_planes[&key].distance(p)?.0 <= 1.5;
                    if nearby >= 4 && supported {
                        break;
                    }
                }
                if nearby < 4 || !supported {
                    continue;
                }
            }
            candidates.push(v);
            highest.insert([p.mm[0], p.mm[1]], v);
        }
        let roofs = triangulate(highest.into_values().collect(), opts)?;
        Ok(Self { candidates, roofs })
    }
}

// A fitted plane can run through two disjoint lines at different heights.
// Only let it support other samples if its own neighbours form one patch.
fn connected(points: &[Point], gap: Radius) -> Res<bool> {
    // GeoRAM orders neighbours by distance to the stored query at index 0.
    if GeoAlu::within(points[0], points[points.len() - 1], gap)? {
        return Ok(true);
    }
    let mut todo = vec![points[0]];
    let mut pending = points[1..].to_vec();
    while let Some(q) = todo.pop() {
        let mut i = 0;
        while i < pending.len() {
            if GeoAlu::within(q, pending[i], gap)? {
                todo.push(pending.swap_remove(i));
            } else {
                i += 1;
            }
        }
        if pending.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn offset(p: Point, origin: Point) -> [f64; 3] {
    std::array::from_fn(|i| (i128::from(p.mm[i]) - i128::from(origin.mm[i])) as f64)
}

type Triangle = [usize; 3];
type Edge = (usize, usize);
pub(crate) fn edges([a, b, c]: Triangle) -> [Edge; 3] {
    [(a, b), (b, c), (c, a)]
}

fn neighbours(triangles: &[Triangle]) -> Vec<Vec<usize>> {
    let mut matched = BTreeMap::new();
    let mut links = vec![Vec::<usize>::new(); triangles.len()];
    for (i, &tri) in triangles.iter().enumerate() {
        for (a, b) in edges(tri) {
            if let Some(j) = matched.remove(&(b, a)) {
                links[i].push(j);
                links[j].push(i);
            } else {
                matched.insert((a, b), i);
            }
        }
    }
    links
}

fn triangulate(samples: Vec<RoofSample>, opts: RoofOptions) -> Res<Vec<Roof>> {
    if samples.len() < 3 {
        return Ok(vec![]);
    }
    let origin = samples[0].point;
    let mut xy = Vec::with_capacity(samples.len());
    for v in &samples {
        let [x, y, z] = offset(v.point, origin);
        if x.abs().max(y.abs()).max(z.abs()) > f64::from(u32::MAX) {
            return Err("reconstruction extent exceeds 4294 km, select a smaller tile".into());
        }
        xy.push(Point2::new(x, y));
    }
    let tin =
        DelaunayTriangulation::<Point2<f64>>::bulk_load_stable(xy).map_err(|e| e.to_string())?;
    let mut tris = Vec::new();
    for face in tin.inner_faces() {
        let ids = face.vertices().map(|v| v.index());
        let pts = ids.map(|i| samples[i].point);
        if edges(ids).iter().any(|&(a, b)| {
            let [x, y, _] = offset(samples[a].point, samples[b].point);
            x.hypot(y) > f64::from(opts.gap.0)
        }) {
            continue;
        }
        let Some(fit) = GeoAlu::fit_plane(&pts)? else {
            continue;
        };
        if GeoAlu::slope(fit.normal).0 <= 65.0 {
            tris.push(ids)
        }
    }
    let graph = neighbours(&tris);
    let mut taken = vec![false; tris.len()];
    let mut roofs = Vec::new();
    for start in 0..tris.len() {
        if taken[start] {
            continue;
        }
        let mut stack = vec![start];
        let mut triangles = Vec::new();
        let mut map = BTreeMap::new();
        let mut vertices = Vec::new();
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut taken[i], true) {
                continue;
            }
            triangles.push(tris[i].map(|v| {
                *map.entry(v).or_insert_with(|| {
                    vertices.push(samples[v]);
                    vertices.len() - 1
                })
            }));
            stack.extend(graph[i].iter().copied());
        }
        if triangles.len() < 2 {
            continue;
        }
        split_fans(&mut vertices, &mut triangles);
        roofs.push(segment(vertices, triangles, opts.tolerance)?);
    }
    Ok(roofs)
}

// Filtering the triangulation can leave separate boundary loops touching
// at one sample. Give each incident fan its own vertex before extrusion.
fn split_fans(vertices: &mut Vec<RoofSample>, triangles: &mut [Triangle]) {
    let graph = neighbours(triangles);
    let mut fans = vec![Vec::new(); vertices.len()];
    for (i, t) in triangles.iter().enumerate() {
        for &v in t {
            fans[v].push(i);
        }
    }
    let mut seen = vec![usize::MAX; triangles.len()];
    for (v, incident) in fans.into_iter().enumerate() {
        let mut first = true;
        for start in incident {
            if seen[start] == v {
                continue;
            }
            let replacement = if first {
                v
            } else {
                vertices.push(vertices[v]);
                vertices.len() - 1
            };
            first = false;
            let mut queue = vec![start];
            while let Some(i) = queue.pop() {
                if seen[i] == v {
                    continue;
                }
                if let Some(slot) = triangles[i].iter_mut().find(|value| **value == v) {
                    seen[i] = v;
                    *slot = replacement;
                    queue.extend(graph[i].iter().copied());
                }
            }
        }
    }
}

// Start from the largest triangles. Compare every new point to a fixed
// plane so gradual changes in slope cannot propagate across a ridge.
fn segment(vertices: Vec<RoofSample>, triangles: Vec<Triangle>, tol: Radius) -> Res<Roof> {
    let graph = neighbours(&triangles);
    let mut order: Vec<_> = (0..triangles.len()).collect();
    let area = |i: usize| {
        let [a, b, c] = triangles[i].map(|v| vertices[v].point);
        let [x, y, _] = offset(b, a);
        let [u, v, _] = offset(c, a);
        (x * v - y * u).abs()
    };
    order.sort_by(|&i, &j| area(j).total_cmp(&area(i)));
    let mut patches = vec![usize::MAX; triangles.len()];
    let mut planes = Vec::new();
    let mut sizes = Vec::new();
    for start in order {
        if patches[start] != usize::MAX {
            continue;
        }
        let seed = GeoAlu::fit_plane(&triangles[start].map(|i| vertices[i].point))?
            .ok_or("invalid seed triangle")?;
        let mut group = BTreeSet::new();
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if patches[i] != usize::MAX {
                continue;
            }
            let mut ok = true;
            for v in triangles[i] {
                if !GeoAlu::planar(seed.distance(vertices[v].point)?, tol) {
                    ok = false;
                    break;
                }
            }
            if !ok && i != start {
                continue;
            }
            patches[i] = planes.len();
            group.extend(triangles[i]);
            stack.extend(graph[i].iter().copied());
        }
        sizes.push(group.len());
        let points: Vec<_> = group.into_iter().map(|i| vertices[i].point).collect();
        let plane = GeoAlu::fit_plane(&points)?
            .filter(|p| p.normal.xyz()[2] > 0.4)
            .unwrap_or(seed);
        planes.push(plane);
    }
    let mut roof = Roof {
        vertices,
        triangles,
        patches,
        planes,
        seams: vec![],
    };
    for (i, adjacent) in graph.iter().enumerate() {
        for &j in adjacent {
            let (a, b) = (roof.patches[i], roof.patches[j]);
            if i >= j || a == b || sizes[a] < 4 || sizes[b] < 4 {
                continue;
            }
            if let Some(line) = roof.intersection(i, j, tol)? {
                roof.seams.push(line);
            }
        }
    }
    Ok(roof)
}

impl Roof {
    fn intersection(&self, i: usize, j: usize, tol: Radius) -> Res<Option<Seam>> {
        let ids = [self.patches[i], self.patches[j]];
        let [a, b] = ids.map(|k| self.planes[k]);
        let origin = self.vertices[0].point;
        // Write the planes as z = sx*x + sy*y + h and solve for equal z.
        let coefficients = |p: PlaneFit| -> Res<[f64; 3]> {
            let [x, y, z] = p.normal.xyz();
            let h = p.elevation_delta_mm(origin)?.ok_or("vertical roof plane")?;
            Ok([-x / z, -y / z, h])
        };
        let ([u, v, w], [r, s, t]) = (coefficients(a)?, coefficients(b)?);
        let (dx, dy) = (u - r, v - s);
        let scale = dx * dx + dy * dy;
        if scale < 1e-8 {
            return Ok(None);
        }
        let mut ends = [[0.; 3]; 2];
        let mut n = 0;
        let mut sign = [0.; 2];
        for (idx, tri) in [i, j].into_iter().enumerate() {
            for k in self.triangles[tri] {
                let [x, y, _] = offset(self.vertices[k].point, origin);
                let d = dx * x + dy * y + w - t;
                if self.triangles[if idx == 0 { j } else { i }].contains(&k) {
                    if idx == 0 {
                        if d.abs() / scale.sqrt() > 3. * f64::from(tol.0) + 1e-6 {
                            return Ok(None);
                        }
                        let (x, y) = (x - d * dx / scale, y - d * dy / scale);
                        ends[n] = [x, y, u * x + v * y + w];
                        n += 1;
                    }
                } else {
                    sign[idx] = d;
                }
            }
        }
        if (ends[0][0] - ends[1][0]).hypot(ends[0][1] - ends[1][1]) < 1e-6 {
            return Ok(None);
        }
        // Along the normal to the intersection both sides must fall
        // away from a ridge (or rise away from a valley).
        let opposing = (u * dx + v * dy) * (r * dx + s * dy) < 0.;
        let kind = if opposing && sign[0] < 0. && sign[1] > 0. {
            SeamKind::Ridge
        } else if opposing && sign[0] > 0. && sign[1] < 0. {
            SeamKind::Valley
        } else {
            SeamKind::Crease
        };
        Ok(Some(Seam {
            planes: ids,
            kind,
            ends,
        }))
    }
}
