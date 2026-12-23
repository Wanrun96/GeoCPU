//! Height relative to an external ground survey and conservative surface labels.
use crate::{GeoAlu, GeoRam, Metres, PlaneFit, Point, Radius, Res};

/// Ground control locations indexed in XY. Only the last Z at each XY is used.
#[derive(Debug, Default)]
pub struct GroundModel {
    xy: GeoRam,
}

fn project(mut point: Point) -> Point {
    point.mm[2] = 0;
    point
}

impl GroundModel {
    pub fn store(&mut self, ground: Point) -> Res<()> {
        self.xy.store(project(ground), ground)
    }

    /// Interpolate ground from at most four XY neighbours within the given
    /// radius. Squared inverse distance weights favour the closest controls.
    /// No local support yields None. A missing frame is a caller error.
    pub fn height_above(&mut self, point: Point, radius: Radius) -> Res<Option<Metres>> {
        Self::interpolate(self.reader(point.frame)?, point, radius)
    }
    pub(crate) fn reader(&mut self, frame: u32) -> Res<crate::ReadFrame<'_>> {
        self.xy.read_frame(frame)
    }
    pub(crate) fn interpolate(
        xy: crate::ReadFrame<'_>,
        point: Point,
        radius: Radius,
    ) -> Res<Option<Metres>> {
        let q = project(point);
        let mut weighted = 0.0;
        let mut weights = 0.0;
        for key in xy.nearest_k(q, 4)? {
            if !GeoAlu::within(q, key, radius)? {
                break;
            }
            let z = xy.lookup(key).expect("stored ground address").mm[2];
            let dz = (i128::from(point.mm[2]) - i128::from(z)) as f64;
            if key == q {
                return Ok(Some(Metres(dz / 1000.0)));
            }
            let dx = q.mm[0].abs_diff(key.mm[0]) as f64;
            let dy = q.mm[1].abs_diff(key.mm[1]) as f64;
            let weight = 1.0 / (dx * dx + dy * dy);
            weighted += weight * dz;
            weights += weight;
        }
        Ok((weights > 0.0).then(|| Metres(weighted / weights / 1000.0)))
    }
}

/// Local shape evidence, not an object or building identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceClass {
    Rough,
    Unsupported,
    Plane,
    TerrainCandidate,
    RoofCandidate,
}

impl SurfaceClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rough => "rough",
            Self::Unsupported => "unsupported",
            Self::Plane => "plane",
            Self::TerrainCandidate => "terrain_candidate",
            Self::RoofCandidate => "roof_candidate",
        }
    }
}

impl PlaneFit {
    /// Label a query near the sampled patch. Without a local ground reference,
    /// even a perfectly horizontal surface can only be called a plane.
    pub fn classify(
        &self,
        query: Point,
        height: Option<Metres>,
        tolerance: Radius,
    ) -> Res<SurfaceClass> {
        let distance = self.distance(query)?;
        if !GeoAlu::planar(self.rms, tolerance) {
            return Ok(SurfaceClass::Rough);
        }
        if !self.in_support(query) || distance.0 > 2.0 * f64::from(tolerance.0) / 1000.0 {
            return Ok(SurfaceClass::Unsupported);
        }
        let slope = GeoAlu::slope(self.normal).0;
        Ok(match height {
            Some(Metres(h)) if h.abs() <= 0.30 && slope <= 45.0 => SurfaceClass::TerrainCandidate,
            Some(Metres(h)) if h.is_finite() && h >= 2.0 && slope <= 65.0 => {
                SurfaceClass::RoofCandidate
            }
            _ => SurfaceClass::Plane,
        })
    }
}
