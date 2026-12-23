#![forbid(unsafe_code)]
mod input;
mod report;

use geocpu::{Cpu, GeoAlu, GeoRam, GroundModel, Kernel, Point, PointBlock, Program, Radius};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;

const HELP: &str = concat!(
    "GeoCPU ",
    env!("CARGO_PKG_VERSION"),
    "
  geocpu [PROGRAM.geo]
  geocpu compile PROGRAM.geo [--origin-mm X Y Z]
  geocpu batch PROGRAM.geo POINTS.csv [--summary]
  geocpu batch PROGRAM.geo POINTS.las --las-metres [--class N] [--summary]
  geocpu knn POINTS.csv QUERIES.csv K
  geocpu knn POINTS.las QUERIES.csv K --las-metres [--class N]
  geocpu reconstruct POINTS OUTPUT_DIR --ground GROUND.csv [--k N] [--gap-mm N]
                     [--rms-mm N] [--las-metres] [--class N]
  geocpu surface POINTS.csv QUERIES.csv K [--ground GROUND.csv] [--rms-mm N] [--robust]
  geocpu surface POINTS.las QUERIES.csv K --las-metres [--class N] [--ground GROUND.csv] [--rms-mm N] [--robust]

CSV requires x_mm,y_mm,z_mm. Use --las-metres for metric LAS, LAZ or COPC.
Optionally crop any input cloud with --box-mm X0 Y0 Z0 X1 Y1 Z1.
Inputs must already share the program's Cartesian frame."
);
const BLOCK: usize = 65_536;

struct Stream<W> {
    plan: Kernel,
    output: W,
    summary: bool,
    block: PointBlock,
    ids: Vec<u64>,
    distances: Vec<f64>,
    mask: Vec<u8>,
    processed: u64,
    hits: u64,
    min: f64,
    max: f64,
}

impl<W: Write> Stream<W> {
    fn new(plan: Kernel, mut output: W, summary: bool) -> io::Result<Self> {
        let distance = plan.is_distance();
        let frame = plan.frame();
        if !summary {
            writeln!(
                output,
                "row,{}",
                if distance { "distance_m" } else { "match" }
            )?;
        }
        Ok(Self {
            plan,
            output,
            summary,
            block: PointBlock::with_capacity(Point { frame, mm: [0; 3] }, BLOCK),
            ids: Vec::with_capacity(BLOCK),
            distances: Vec::new(),
            mask: Vec::new(),
            processed: 0,
            hits: 0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        })
    }

    fn add(&mut self, row: u64, mm: [i64; 3]) -> io::Result<()> {
        let p = Point {
            frame: self.plan.frame(),
            mm,
        };
        // Every point has the plan frame. A failed push means the current
        // origin is too far away. Emit previous rows before rebasing.
        if self.block.is_empty() || self.block.len() == BLOCK || self.block.push(p).is_err() {
            self.flush_block()?;
            self.block.clear(p);
            self.block.push(p).map_err(io::Error::other)?;
        }
        self.ids.push(row);
        Ok(())
    }

    fn flush_block(&mut self) -> io::Result<()> {
        let len = self.block.len();
        if len == 0 {
            return Ok(());
        }
        debug_assert_eq!(len, self.ids.len());
        if self.plan.is_distance() {
            self.distances.resize(len, 0.0);
            self.plan
                .distances_into(&self.block, &mut self.distances)
                .map_err(io::Error::other)?;
            for (&row, &d) in self.ids.iter().zip(&self.distances) {
                if self.summary {
                    self.min = self.min.min(d);
                    self.max = self.max.max(d);
                } else {
                    writeln!(self.output, "{row},{d}")?;
                }
            }
        } else {
            self.mask.resize(len, 0);
            self.plan
                .mask_into(&self.block, &mut self.mask)
                .map_err(io::Error::other)?;
            if self.summary {
                self.hits += self.mask.iter().map(|&v| u64::from(v)).sum::<u64>();
            } else {
                for (&row, &hit) in self.ids.iter().zip(&self.mask) {
                    writeln!(self.output, "{row},{hit}")?;
                }
            }
        }
        self.processed += len as u64;
        self.ids.clear();
        Ok(())
    }

    fn finish(mut self, rows: u64) -> io::Result<()> {
        self.flush_block()?;
        if self.summary {
            writeln!(self.output, "rows={rows} processed={}", self.processed)?;
            if self.plan.is_distance() {
                if self.processed > 0 {
                    writeln!(self.output, "min_m={} max_m={}", self.min, self.max)?;
                }
            } else {
                writeln!(self.output, "matches={}", self.hits)?;
            }
        }
        self.output.flush()
    }
}

fn program(path: &Path) -> Result<Program, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Program::assemble(&source)
}

fn open_input(path: &Path) -> Result<BufReader<File>, String> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Batch,
    Knn,
    Surface,
    Reconstruct,
}

struct Options {
    las: bool,
    class: Option<u8>,
    summary: bool,
    ground: Option<OsString>,
    tolerance: Radius,
    robust: bool,
    k: usize,
    gap: Radius,
    crop: Option<input::Crop>,
}

impl Options {
    fn parse(flags: &[OsString], mode: Mode) -> Result<Self, String> {
        let (mut las, mut summary, mut class) = (false, false, None);
        let (mut ground, mut tolerance) = (None, None);
        let mut robust = false;
        let (mut k, mut gap) = (None, None);
        let mut crop = None;
        let mut iter = flags.iter();
        while let Some(flag) = iter.next() {
            match flag.to_str() {
                Some("--box-mm") if crop.is_none() => {
                    let mut bounds = [0i64; 6];
                    for x in &mut bounds {
                        *x = iter
                            .next()
                            .and_then(|v| v.to_str()?.parse().ok())
                            .ok_or("expected --box-mm X0 Y0 Z0 X1 Y1 Z1")?;
                    }
                    if (0..3).any(|i| bounds[i] > bounds[i + 3]) {
                        return Err("inverted --box-mm".into());
                    }
                    crop = Some(input::Crop(bounds));
                }
                Some("--summary") if mode == Mode::Batch => summary = true,
                Some("--robust") if mode == Mode::Surface && !robust => robust = true,
                Some("--k") if mode == Mode::Reconstruct && k.is_none() => {
                    k = Some(
                        iter.next()
                            .and_then(|v| v.to_str()?.parse().ok())
                            .filter(|v| (3..=255).contains(v))
                            .ok_or("expected --k in 3..255")?,
                    );
                }
                Some("--gap-mm") if mode == Mode::Reconstruct && gap.is_none() => {
                    gap = Some(
                        iter.next()
                            .and_then(|v| v.to_str()?.parse().ok())
                            .filter(|v| *v > 0)
                            .ok_or("expected positive --gap-mm")?,
                    );
                }
                Some("--ground")
                    if matches!(mode, Mode::Surface | Mode::Reconstruct) && ground.is_none() =>
                {
                    ground = Some(iter.next().ok_or("expected --ground GROUND.csv")?.clone());
                }
                Some("--rms-mm")
                    if matches!(mode, Mode::Surface | Mode::Reconstruct) && tolerance.is_none() =>
                {
                    tolerance = Some(
                        iter.next()
                            .and_then(|v| v.to_str())
                            .and_then(|v| v.parse::<u32>().ok())
                            .ok_or("expected --rms-mm in 0..4294967295")?,
                    );
                }
                Some("--las-metres") => las = true,
                Some("--class") if class.is_none() => {
                    class = Some(
                        iter.next()
                            .and_then(|s| s.to_str())
                            .and_then(|s| s.parse::<u8>().ok())
                            .ok_or("expected --class 0..255")?,
                    );
                }
                _ => return Err(HELP.into()),
            }
        }
        if !las && class.is_some() {
            return Err("--class requires --las-metres".into());
        }
        Ok(Self {
            las,
            class,
            summary,
            ground,
            tolerance: Radius(tolerance.unwrap_or(100)),
            robust,
            k: k.unwrap_or(16),
            gap: Radius(gap.unwrap_or(4000)),
            crop,
        })
    }

    fn read(
        &self,
        input: BufReader<File>,
        mut add: impl FnMut(u64, [i64; 3]) -> io::Result<()>,
    ) -> io::Result<u64> {
        let selected = |row, p| {
            if self.crop.is_none_or(|b| b.contains(p)) {
                add(row, p)
            } else {
                Ok(())
            }
        };
        if self.las {
            input::las(input, self.class, self.crop, selected)
        } else {
            input::csv(input, selected)
        }
    }
}

fn batch(source: &Path, path: &Path, flags: &[OsString]) -> Result<(), String> {
    let opts = Options::parse(flags, Mode::Batch)?;
    let plan = Kernel::compile(&program(source)?)?;
    let input = open_input(path)?;
    let mut stream = Stream::new(plan, BufWriter::new(io::stdout().lock()), opts.summary)
        .map_err(|e| e.to_string())?;
    let rows = opts.read(input, |id, mm| stream.add(id, mm));
    output_status(rows.and_then(|count| stream.finish(count)))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn spatial_query(
    mode: Mode,
    path: &Path,
    queries: &Path,
    k: usize,
    flags: &[OsString],
) -> Result<(), String> {
    let opts = Options::parse(flags, mode)?;
    if mode == Mode::Surface && k < 3 {
        return Err("surface requires K >= 3".into());
    }
    let input = open_input(queries)?;
    let mut ram = GeoRam::default();
    opts.read(open_input(path)?, |_, mm| {
        let key = Point { frame: 1, mm };
        ram.store(key, key).map_err(io::Error::other)
    })
    .map_err(|e| format!("{}: {e}", path.display()))?;
    ram.prepare(1)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let out = BufWriter::new(io::stdout().lock());
    let result = if mode == Mode::Surface {
        let ground = opts
            .ground
            .as_deref()
            .map(|path| read_ground(Path::new(path)))
            .transpose()?;
        write_surfaces(&mut ram, input, k, ground, &opts, out)
    } else {
        write_neighbors(&mut ram, input, k, out)
    };
    output_status(result).map_err(|e| format!("{}: {e}", queries.display()))
}

fn read_ground(path: &Path) -> Result<GroundModel, String> {
    let mut ground = GroundModel::default();
    let count = input::csv(open_input(path)?, |_, mm| {
        ground
            .store(Point { frame: 1, mm })
            .map_err(io::Error::other)
    })
    .map_err(|e| format!("{}: {e}", path.display()))?;
    if count == 0 {
        return Err(format!("{}: empty ground model", path.display()));
    }
    Ok(ground)
}

fn write_surfaces(
    ram: &mut GeoRam,
    queries: impl io::BufRead,
    k: usize,
    mut ground: Option<GroundModel>,
    opts: &Options,
    mut out: impl Write,
) -> io::Result<()> {
    let tolerance = opts.tolerance;
    writeln!(
        out,
        "query,nx,ny,nz,rms_m,slope_deg,aspect_deg,above_ground_m,surface"
    )?;
    input::csv(queries, |id, mm| {
        let q = Point { frame: 1, mm };
        let result = if opts.robust {
            ram.adaptive_plane(q, k, tolerance)
        } else {
            ram.fit_plane(q, k)
        };
        let Some(fit) = result.map_err(io::Error::other)? else {
            return writeln!(out, "{id},,,,,,,,degenerate");
        };
        let height = match &mut ground {
            Some(model) => model
                .height_above(q, Radius(30_000))
                .map_err(io::Error::other)?,
            None => None,
        };
        let class = fit
            .classify(q, height, tolerance)
            .map_err(io::Error::other)?;
        let [nx, ny, nz] = fit.normal.xyz();
        let slope = GeoAlu::slope(fit.normal).0;
        let aspect = GeoAlu::aspect(fit.normal)
            .map(|a| a.0.to_string())
            .unwrap_or_default();
        let above = height.map(|h| h.0.to_string()).unwrap_or_default();
        writeln!(
            out,
            "{id},{nx},{ny},{nz},{},{slope},{aspect},{above},{}",
            fit.rms.0,
            class.as_str()
        )
    })?;
    out.flush()
}

fn write_neighbors(
    ram: &mut GeoRam,
    queries: impl io::BufRead,
    k: usize,
    mut out: impl Write,
) -> io::Result<()> {
    writeln!(out, "query,rank,x_mm,y_mm,z_mm,distance_m")?;
    input::csv(queries, |id, mm| {
        let query = Point { frame: 1, mm };
        let keys = ram.nearest_k(query, k).map_err(io::Error::other)?;
        for (i, key) in keys.into_iter().enumerate() {
            let [x, y, z] = key.mm;
            let distance = GeoAlu::distance(query, key).map_err(io::Error::other)?.0;
            writeln!(out, "{id},{},{x},{y},{z},{distance}", i + 1)?;
        }
        Ok(())
    })?;
    out.flush()
}

// A downstream reader such as head may finish before the program does.
fn output_status(status: io::Result<()>) -> Result<(), String> {
    match status {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let code = match args.as_slice() {
        [] => Program::assemble(include_str!("../demo.geo"))?,
        [opt] if opt == "--help" || opt == "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        [opt] if opt == "--version" => {
            println!("geocpu {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [command, source, args @ ..] if command == "compile" => {
            let mut mm = [0i64; 3];
            match args {
                [] => {}
                [flag, coords @ ..] if flag == "--origin-mm" && coords.len() == 3 => {
                    for (slot, value) in mm.iter_mut().zip(coords) {
                        *slot = value
                            .to_str()
                            .and_then(|s| s.parse().ok())
                            .ok_or("expected --origin-mm X Y Z")?;
                    }
                }
                _ => return Err(HELP.into()),
            }
            let kernel = Kernel::compile(&program(source.as_ref())?)?;
            let words = kernel.fpga_words(Point {
                frame: kernel.frame(),
                mm,
            })?;
            let mut out = BufWriter::new(io::stdout().lock());
            return output_status((|| {
                for word in words {
                    for byte in word {
                        write!(out, "{byte:02x}")?
                    }
                    writeln!(out)?;
                }
                out.flush()
            })());
        }
        [command, source, path, flags @ ..] if command == "batch" => {
            return batch(source.as_ref(), path.as_ref(), flags)
        }
        [command, path, queries, count, flags @ ..] if command == "knn" || command == "surface" => {
            let k = count
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&n| n > 0)
                .ok_or("K must be a positive integer")?;
            let mode = if command == "surface" {
                Mode::Surface
            } else {
                Mode::Knn
            };
            return spatial_query(mode, path.as_ref(), queries.as_ref(), k, flags);
        }
        [command, path, output, flags @ ..] if command == "reconstruct" => {
            let opts = Options::parse(flags, Mode::Reconstruct)?;
            let mut ground = read_ground(Path::new(
                opts.ground
                    .as_ref()
                    .ok_or("reconstruct requires --ground GROUND.csv")?,
            ))?;
            let mut points = Vec::new();
            opts.read(open_input(path.as_ref())?, |_, mm| {
                points.push(Point { frame: 1, mm });
                Ok(())
            })
            .map_err(|e| format!("{}: {e}", Path::new(path).display()))?;
            let survey = geocpu::Survey::reconstruct(
                &points,
                &mut ground,
                geocpu::RoofOptions {
                    k: opts.k,
                    tolerance: opts.tolerance,
                    gap: opts.gap,
                },
            )?;
            report::write(output.as_ref(), &survey, &points)
                .map_err(|e| format!("{}: {e}", Path::new(output).display()))?;
            return output_status(writeln!(
                io::stdout().lock(),
                "points={} candidates={} components={}",
                points.len(),
                survey.candidates.len(),
                survey.roofs.len()
            ));
        }
        [path]
            if path != "batch"
                && path != "knn"
                && path != "surface"
                && path != "reconstruct"
                && path != "compile" =>
        {
            program(path.as_ref())?
        }
        _ => return Err(HELP.into()),
    };
    let mut output = io::stdout().lock();
    let mut status = Ok(());
    let execution = Cpu::default().run(&code, |pc, w, desc| {
        if status.is_ok() {
            status = writeln!(output, "{pc:04}  {w:02X?}  {desc}");
        }
    });
    output_status(status)?;
    execution
}
