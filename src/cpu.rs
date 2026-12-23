use crate::program::{Literal, Op, ISA};
use crate::{AreaVector, Bounds, Degrees, GeoAlu, Metres, Normal, Point, Program, Res, Vector};
use crate::{GeoRam, Radius};

#[derive(Default, Debug)]
pub struct Cpu {
    p: [Option<Point>; 16],
    v: [Option<Vector>; 16],
    d: [Option<Metres>; 16],
    a: [Option<Degrees>; 16],
    c: [Option<AreaVector>; 16],
    n: [Option<Normal>; 16],
    b: [Option<Bounds>; 16],
    f: [Option<bool>; 16],
    r: [Option<Radius>; 16],
    memory: GeoRam,
    pc: usize,
}

fn read<T: Copy>(bank: &[Option<T>; 16], id: usize, name: char) -> Res<T> {
    bank[id].ok_or_else(|| format!("uninitialized {name}{id}"))
}

impl Cpu {
    pub fn point(&self, i: usize) -> Option<Point> {
        self.p.get(i).copied().flatten()
    }
    pub fn vector(&self, i: usize) -> Option<Vector> {
        self.v.get(i).copied().flatten()
    }
    pub fn distance(&self, i: usize) -> Option<Metres> {
        self.d.get(i).copied().flatten()
    }
    pub fn angle(&self, i: usize) -> Option<Degrees> {
        self.a.get(i).copied().flatten()
    }
    pub fn area_vector(&self, i: usize) -> Option<AreaVector> {
        self.c.get(i).copied().flatten()
    }
    pub fn normal(&self, i: usize) -> Option<Normal> {
        self.n.get(i).copied().flatten()
    }
    pub fn bounds(&self, i: usize) -> Option<Bounds> {
        self.b.get(i).copied().flatten()
    }
    pub fn flag(&self, i: usize) -> Option<bool> {
        self.f.get(i).copied().flatten()
    }
    pub fn radius(&self, i: usize) -> Option<Radius> {
        self.r.get(i).copied().flatten()
    }
    pub fn memory_mut(&mut self) -> &mut GeoRam {
        &mut self.memory
    }
    pub fn pc(&self) -> usize {
        self.pc
    }
    pub fn lookup(&self, address: Point) -> Option<Point> {
        self.memory.lookup(address)
    }

    /// Bind an input point to an existing program without reassembling literals.
    pub fn set_point(&mut self, i: usize, p: Point) -> Res<()> {
        *self.p.get_mut(i).ok_or("expected P0..P15")? = Some(p);
        Ok(())
    }

    /// Start at instruction zero and preserve registers and memory between runs.
    pub fn run(&mut self, program: &Program, trace: impl FnMut(usize, [u8; 4], &str)) -> Res<()> {
        self.run_limited(program, program.words().len().max(1_000_000), trace)
    }
    /// Bound the number of executed instructions, including branches.
    pub fn run_limited(
        &mut self,
        program: &Program,
        limit: usize,
        mut trace: impl FnMut(usize, [u8; 4], &str),
    ) -> Res<()> {
        self.run_inspected(program, limit, |cpu, word, text| trace(cpu.pc, word, text))
    }

    /// Inspect registers after each successful instruction, before advancing PC.
    pub fn run_inspected(
        &mut self,
        program: &Program,
        limit: usize,
        mut inspect: impl FnMut(&Self, [u8; 4], &str),
    ) -> Res<()> {
        self.drive(program, limit, |cpu, word, next| {
            inspect(cpu, word, &cpu.trace_line(word, next))
        })
    }

    /// Use the same execution path without building any trace strings.
    pub fn run_quiet(&mut self, program: &Program) -> Res<()> {
        self.drive(program, program.words().len().max(1_000_000), |_, _, _| {})
    }

    fn drive(
        &mut self,
        program: &Program,
        mut remaining: usize,
        mut observe: impl FnMut(&Self, [u8; 4], usize),
    ) -> Res<()> {
        self.pc = 0;
        while let Some(&word) = program.words().get(self.pc) {
            let result = if remaining == 0 {
                Err("instruction limit exceeded".into())
            } else {
                self.execute(word, program)
            };
            let next = result
                .map_err(|e| format!("line {}, pc {}: {e}", program.line(self.pc), self.pc))?;
            observe(self, word, next);
            self.pc = next;
            remaining -= 1;
        }
        Ok(())
    }

    pub(crate) fn execute(&mut self, word: [u8; 4], program: &Program) -> Res<usize> {
        let [opcode, out, x, packed] = word.map(usize::from);
        let (y, z) = (packed & 0x0f, packed >> 4);
        let p = |i| read(&self.p, i, 'P');
        let v = |i| read(&self.v, i, 'V');
        let n = |i| read(&self.n, i, 'N');
        let op = ISA[opcode].0;
        // The assembler enforces banks and literal tags. Each instruction completes
        // all fallible reads and arithmetic before replacing its destination.
        match op {
            Op::Point | Op::Vector => {
                let Literal::Xyz(frame, mm) = program.literal(word) else {
                    unreachable!("verified literal")
                };
                if op == Op::Point {
                    self.p[out] = Some(Point { frame, mm })
                } else {
                    self.v[out] = Some(Vector { frame, mm })
                }
            }
            Op::Delta => self.v[out] = Some(GeoAlu::delta(p(x)?, p(y)?)?),
            Op::Move => self.p[out] = Some(GeoAlu::translate(p(x)?, v(y)?)?),
            Op::Dist => self.d[out] = Some(GeoAlu::distance(p(x)?, p(y)?)?),
            Op::Store => {
                let (address, value) = (p(out)?, p(x)?);
                self.memory.store(address, value)?;
            }
            Op::Load => self.p[out] = Some(self.lookup(p(x)?).ok_or("unmapped coordinate")?),
            Op::Angle => {
                let Literal::Angle(degrees) = program.literal(word) else {
                    unreachable!("verified literal")
                };
                self.a[out] = Some(degrees);
            }
            Op::Midpoint => self.p[out] = Some(GeoAlu::midpoint(p(x)?, p(y)?)?),
            Op::AngleBetween => self.a[out] = Some(GeoAlu::angle(v(x)?, v(y)?)?),
            Op::Cross => self.c[out] = Some(GeoAlu::cross(v(x)?, v(y)?)?),
            Op::Normal => self.n[out] = Some(GeoAlu::normal(read(&self.c, x, 'C')?)?),
            Op::Slope => self.a[out] = Some(GeoAlu::slope(n(x)?)),
            Op::Aspect => self.a[out] = Some(GeoAlu::aspect(n(x)?)?),
            Op::Rotate => self.v[out] = Some(GeoAlu::rotate(v(x)?, v(y)?, read(&self.a, z, 'A')?)?),
            Op::Bound => self.b[out] = Some(GeoAlu::bounds(p(x)?, p(y)?)?),
            Op::Inside => self.f[out] = Some(GeoAlu::inside(p(x)?, read(&self.b, y, 'B')?)?),
            Op::Near => self.p[out] = Some(self.memory.nearest(p(x)?)?),
            Op::And | Op::Or | Op::Xor | Op::Not => {
                let a = read(&self.f, x, 'F')?;
                let b = if op == Op::Not {
                    false
                } else {
                    read(&self.f, y, 'F')?
                };
                self.f[out] = Some(op.logic(a, b));
            }
            Op::Fit | Op::RobustFit => {
                let fit = if op == Op::Fit {
                    self.memory
                        .fit_plane(p(x)?, packed)?
                        .ok_or("no unique plane normal")?
                } else {
                    let q = p(x & 15)?;
                    let tolerance = read(&self.r, x >> 4, 'R')?;
                    let points = self.memory.nearest_k(q, packed)?;
                    if points.len() != packed {
                        return Err(format!(
                            "GRFIT requires {packed} addresses, found {}",
                            points.len()
                        ));
                    }
                    GeoAlu::ransac(&points, tolerance)?
                        .filter(|c| 2 * c.inliers.len() > packed)
                        .ok_or("no majority plane consensus")?
                        .plane
                };
                self.n[out & 15] = Some(fit.normal);
                self.d[out >> 4] = Some(fit.rms);
            }
            Op::Planar => {
                self.f[out] = Some(GeoAlu::planar(
                    read(&self.d, x, 'D')?,
                    read(&self.r, y, 'R')?,
                ));
            }
            Op::Knn => {
                // Byte 3 is the full count, including 16. The query may be
                // inside the output range. Commit only a complete result.
                let keys = self.memory.nearest_k(p(x)?, packed)?;
                if keys.len() != packed {
                    return Err(format!(
                        "GKNN requires {packed} addresses, found {}",
                        keys.len()
                    ));
                }
                for (slot, key) in self.p[out..out + packed].iter_mut().zip(keys) {
                    *slot = Some(key);
                }
            }
            Op::Inclination => self.a[out] = Some(GeoAlu::inclination(p(x)?, p(y)?)?),
            Op::Plane => self.n[out] = Some(GeoAlu::plane(p(x)?, p(y)?, p(z)?)?),
            Op::Radius => {
                let Literal::Radius(radius) = program.literal(word) else {
                    unreachable!("verified literal")
                };
                self.r[out] = Some(radius);
            }
            Op::Within => self.f[out] = Some(GeoAlu::within(p(x)?, p(y)?, read(&self.r, z, 'R')?)?),
            Op::Jump | Op::IfTrue | Op::IfFalse => {
                if op == Op::Jump || read(&self.f, out, 'F')? == (op == Op::IfTrue) {
                    return Ok(u16::from_le_bytes([word[2], word[3]]) as usize);
                }
            }
            Op::Halt => return Ok(program.words().len()),
        }
        Ok(self.pc + 1)
    }

    // Called only after a successful instruction. Keep the 0.1 trace stable.
    fn trace_line(&self, word: [u8; 4], next: usize) -> String {
        let [code, i, j, count] = word.map(usize::from);
        let (op, name, banks) = ISA[code];
        let point = |index: usize| {
            let p = self.p[index].unwrap();
            format!("P{index} = F{} {:?} mm", p.frame, p.mm)
        };
        let value = match op {
            Op::Fit | Op::RobustFit => {
                let (n, d) = (i & 15, i >> 4);
                let normal = self.n[n].unwrap();
                format!(
                    "N{n} = F{} {:.9?} | D{d} = {:.9} m",
                    normal.frame(),
                    normal.xyz(),
                    self.d[d].unwrap().0
                )
            }
            Op::Knn => (i..i + count).map(point).collect::<Vec<_>>().join(" | "),
            Op::Jump | Op::IfTrue | Op::IfFalse => format!("pc = {next}"),
            Op::Halt => "stopped".into(),
            Op::Radius => format!("R{i} = {} mm", self.r[i].unwrap().0),
            Op::Store => format!("mem[P{i}] = P{j}"),
            Op::Delta => format!("V{i} = {:?} mm", self.v[i].unwrap().mm),
            _ => match banks.as_bytes()[0] {
                b'P' => point(i),
                b'V' => {
                    let v = self.v[i].unwrap();
                    format!("V{i} = F{} {:?} mm", v.frame, v.mm)
                }
                b'D' => format!("D{i} = {:.6} m", self.d[i].unwrap().0),
                b'A' => format!("A{i} = {:.6} deg", self.a[i].unwrap().0),
                b'C' => {
                    let c = self.c[i].unwrap();
                    format!("C{i} = F{} {:?} mm^2", c.frame, c.mm2)
                }
                b'N' => {
                    let n = self.n[i].unwrap();
                    format!("N{i} = F{} {:.9?}", n.frame(), n.xyz())
                }
                b'B' => {
                    let b = self.b[i].unwrap();
                    format!("B{i} = F{} {:?} .. {:?} mm", b.frame, b.min_mm, b.max_mm)
                }
                b'F' => format!("F{i} = {}", self.f[i].unwrap()),
                _ => unreachable!("unknown result bank"),
            },
        };
        format!("{name:<7} {value}")
    }
}
