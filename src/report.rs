//! Output files share a local origin so large survey eastings survive OBJ import.
use geocpu::{GeoAlu, Point, Survey};
use std::fs::{create_dir, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

fn relative(p: Point, origin: Point) -> [f64; 3] {
    std::array::from_fn(|i| (i128::from(p.mm[i]) - i128::from(origin.mm[i])) as f64 / 1000.)
}

pub fn write(dir: &Path, survey: &Survey, points: &[Point]) -> io::Result<()> {
    let origin = survey.candidates.first().map_or(points[0], |v| v.point);
    create_dir(dir)?;
    let writer = |name: &str| File::create_new(dir.join(name)).map(BufWriter::new);
    let mut obj = writer("model.obj")?;
    let mut stats = writer("buildings.csv")?;
    let mut patches = writer("planes.csv")?;
    let mut outline = writer("contours.csv")?;
    let mut candidates = writer("candidates.csv")?;
    let mut seams = writer("seams.csv")?;
    let [x, y, z] = origin.mm;
    writeln!(obj, "# GeoCPU local metres ENU\n# origin_mm {x} {y} {z}")?;
    writeln!(
        stats,
        "building,vertices,triangles,patches,wall_panels,footprint_m2,volume_m3"
    )?;
    writeln!(
        patches,
        "building,patch,nx,ny,nz,slope_deg,aspect_deg,rms_m"
    )?;
    writeln!(outline, "building,x1_m,y1_m,x2_m,y2_m")?;
    writeln!(
        seams,
        "building,patch_a,patch_b,kind,x1_m,y1_m,z1_m,x2_m,y2_m,z2_m"
    )?;
    writeln!(candidates, "x_mm,y_mm,z_mm")?;
    for v in &survey.candidates {
        let [x, y, z] = v.point.mm;
        writeln!(candidates, "{x},{y},{z}")?;
    }
    let mut html = writer("index.html")?;
    let (begin, end) = include_str!("../examples/surface/model.html")
        .split_once("/*SURVEY*/")
        .unwrap();
    writeln!(
        html,
        "{begin}const origin = ['{x}','{y}','{z}'], buildings = ["
    )?;
    let mut start = 1;
    for (i, r) in survey.roofs.iter().enumerate() {
        let id = i + 1;
        let b = r.building(origin).map_err(io::Error::other)?;
        writeln!(
            stats,
            "{id},{},{},{},{},{:.6},{:.6}",
            r.vertices.len(),
            b.roof.len(),
            r.planes.len(),
            b.walls.len(),
            b.footprint_m2,
            b.volume_m3
        )?;
        writeln!(obj, "o building_{id}")?;
        for &[x, y, z] in &b.vertices {
            writeln!(obj, "v {x:.9} {y:.9} {z:.9}")?;
        }
        for (j, p) in r.planes.iter().enumerate() {
            let [nx, ny, nz] = p.normal.xyz();
            let aspect = GeoAlu::aspect(p.normal)
                .map(|a| a.0.to_string())
                .unwrap_or_default();
            writeln!(
                patches,
                "{id},{j},{nx},{ny},{nz},{},{aspect},{}",
                GeoAlu::slope(p.normal).0,
                p.rms.0
            )?;
        }
        let mut last = None;
        for (tri, &patch) in b.roof.iter().zip(&r.patches) {
            if last != Some(patch) {
                writeln!(obj, "g roof_{id}_{patch}")?;
                last = Some(patch);
            }
            let [a, b, c] = tri.map(|k| k + start);
            writeln!(obj, "f {a} {b} {c}")?;
        }
        writeln!(obj, "g ground_{id}")?;
        for tri in &b.base {
            let [a, b, c] = tri.map(|k| k + start);
            writeln!(obj, "f {a} {b} {c}")?;
        }
        writeln!(obj, "g walls_{id}")?;
        for wall in &b.walls {
            let [a, bb, c, d] = wall.map(|k| k + start);
            writeln!(obj, "f {a} {bb} {c} {d}")?;
            let [x, y, _] = b.vertices[wall[1]];
            let [u, v, _] = b.vertices[wall[0]];
            writeln!(outline, "{id},{x},{y},{u},{v}")?;
        }
        start += b.vertices.len();
        writeln!(
            html,
            "{{id:{id},area:{},vol:{},patches:{},v:{:?},t:{:?},w:{:?},lines:[",
            b.footprint_m2,
            b.volume_m3,
            r.planes.len(),
            b.vertices,
            b.roof,
            b.walls
        )?;
        let shift = relative(r.vertices[0].point, origin);
        for seam in &r.seams {
            let [a, b] = seam.planes;
            let [[x, y, z], [u, v, w]] = seam
                .ends
                .map(|p| std::array::from_fn(|i| shift[i] + p[i] / 1000.));
            writeln!(
                seams,
                "{id},{a},{b},{:?},{x},{y},{z},{u},{v},{w}",
                seam.kind
            )?;
            writeln!(html, "[[{x},{y},{z}],[{u},{v},{w}],'{:?}'],", seam.kind)?;
        }
        writeln!(html, "]}},")?;
    }
    // Decimate the visualization only. CSVs, measurements and OBJ are complete.
    writeln!(html, "]; const count={}, cloud=[", points.len())?;
    for &p in points.iter().step_by(points.len().div_ceil(100_000)) {
        let [x, y, z] = relative(p, origin);
        writeln!(html, "[{x},{y},{z}],")?;
    }
    writeln!(html, "];{end}")?;
    for mut file in [obj, stats, patches, outline, candidates, seams, html] {
        file.flush()?;
    }
    Ok(())
}
