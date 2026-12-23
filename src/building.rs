//! Integrate a piecewise-linear roof down to interpolated ground.
use crate::roof::{edges, offset};
use crate::{Point, Roof};
use std::collections::BTreeSet;

#[derive(Debug)]
pub struct Building {
    /// Metres relative to the chosen origin. Roof vertices, then corresponding ground vertices.
    pub vertices: Vec<[f64; 3]>,
    pub roof: Vec<[usize; 3]>,
    pub base: Vec<[usize; 3]>,
    pub walls: Vec<[usize; 4]>,
    pub footprint_m2: f64,
    pub volume_m3: f64,
}

impl Roof {
    /// Estimate vertical walls at every boundary, including the edges of holes.
    /// The reference point is in the same frame as the roof.
    pub fn building(&self, origin: Point) -> Result<Building, String> {
        let mut vertices = Vec::with_capacity(self.vertices.len() * 2);
        for v in &self.vertices {
            crate::alu::same(origin.frame, v.point.frame)?;
            vertices.push(offset(v.point, origin).map(|x| x / 1000.));
        }
        let n = vertices.len();
        for (i, sample) in self.vertices.iter().enumerate() {
            let [x, y, z] = vertices[i];
            vertices.push([x, y, z - sample.height.0]);
        }
        let mut boundary = BTreeSet::new();
        let mut footprint_m2 = 0.;
        let mut volume_m3 = 0.;
        let mut base = Vec::with_capacity(self.triangles.len());
        for &tri in &self.triangles {
            let [a, b, c] = tri;
            base.push([c + n, b + n, a + n]);
            let [x, y, _] = offset(self.vertices[b].point, self.vertices[a].point);
            let [u, v, _] = offset(self.vertices[c].point, self.vertices[a].point);
            let area = (x * v - y * u) / 2_000_000.;
            footprint_m2 += area;
            volume_m3 += area * tri.iter().map(|&i| self.vertices[i].height.0).sum::<f64>() / 3.;
            for (i, j) in edges(tri) {
                if !boundary.remove(&(j, i)) {
                    boundary.insert((i, j));
                }
            }
        }
        let walls = boundary
            .into_iter()
            .map(|(a, b)| [b, a, a + n, b + n])
            .collect();
        Ok(Building {
            vertices,
            roof: self.triangles.clone(),
            base,
            walls,
            footprint_m2,
            volume_m3,
        })
    }
}
