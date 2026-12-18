#![forbid(unsafe_code)]
mod input;

use geocpu::{BatchPlan, Cpu, Point, PointBlock, Program};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;

const HELP: &str = "GeoCPU 2.0
  geocpu [PROGRAM.geo]
  geocpu batch PROGRAM.geo POINTS.csv [--summary]
  geocpu batch PROGRAM.geo POINTS.las --las-metres [--class N] [--summary]

CSV requires x_mm,y_mm,z_mm. LAS requires uncompressed metric XYZ.
Inputs must already share the program's Cartesian frame.";
const BLOCK: usize = 65_536;

struct Stream<W> {
    plan: BatchPlan,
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
    fn new(plan: BatchPlan, mut output: W, summary: bool) -> io::Result<Self> {
        let distance = matches!(plan, BatchPlan::Distance(_));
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
            block: PointBlock::with_capacity(
                Point {
                    frame: plan.frame(),
                    mm: [0; 3],
                },
                BLOCK,
            ),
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
        if matches!(self.plan, BatchPlan::Distance(_)) {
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
            if matches!(self.plan, BatchPlan::Distance(_)) {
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

fn batch(source: &Path, path: &Path, flags: &[OsString]) -> Result<(), String> {
    let (mut las, mut summary, mut class) = (false, false, None);
    let mut iter = flags.iter();
    while let Some(flag) = iter.next() {
        match flag.to_str() {
            Some("--summary") => summary = true,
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
    let plan = BatchPlan::compile(&program(source)?)?;
    let input = BufReader::new(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?);
    let mut stream = Stream::new(plan, BufWriter::new(io::stdout().lock()), summary)
        .map_err(|e| e.to_string())?;
    let add = |id, mm| stream.add(id, mm);
    let rows = if las {
        input::las(input, class, add)
    } else {
        input::csv(input, add)
    };
    output_status(rows.and_then(|count| stream.finish(count)))
        .map_err(|e| format!("{}: {e}", path.display()))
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
        [command, source, path, flags @ ..] if command == "batch" => {
            return batch(source.as_ref(), path.as_ref(), flags)
        }
        [path] if path != "batch" => program(path.as_ref())?,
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
