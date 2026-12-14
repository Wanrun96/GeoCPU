//! Coordinate register machine. Only the literal pool exposes individual axes.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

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
type Res<T> = Result<T, String>;

// Opcode, assembly mnemonic, operand register banks.
const ISA: [(&str, &str); 7] = [
    ("POINT", "P"),
    ("VECTOR", "V"),
    ("DELTA", "VPP"),
    ("MOVE", "PPV"),
    ("DIST", "DPP"),
    ("STORE", "PP"),
    ("LOAD", "PP"),
];
#[derive(Debug)]
pub struct Program {
    code: Vec<[u8; 4]>,
    pool: Vec<(u32, [i64; 3])>,
    lines: Vec<usize>,
}

fn reg(s: &str, bank: char) -> Res<u8> {
    s.strip_prefix(bank)
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|&i| i < 16)
        .ok_or_else(|| format!("expected {bank}0..{bank}15, got {s}"))
}
impl Program {
    pub fn assemble(source: &str) -> Res<Self> {
        let mut out = Self {
            code: vec![],
            pool: vec![],
            lines: vec![],
        };
        for (i, line) in source.lines().enumerate() {
            let tokens: Vec<_> = line.split('#').next().unwrap().split_whitespace().collect();
            if tokens.is_empty() {
                continue;
            }
            let word = out
                .encode(&tokens)
                .map_err(|e| format!("line {}: {e}", i + 1))?;
            out.code.push(word);
            out.lines.push(i + 1);
        }
        Ok(out)
    }
    pub fn words(&self) -> &[[u8; 4]] {
        &self.code
    }
    fn encode(&mut self, t: &[&str]) -> Res<[u8; 4]> {
        let op = ISA
            .iter()
            .position(|(name, _)| *name == t[0])
            .ok_or_else(|| format!("unknown opcode {}", t[0]))?;
        let banks = ISA[op].1;
        let n = if op < 2 { 6 } else { 1 + banks.len() };
        if t.len() != n {
            return Err(format!("{} expects {} operands", t[0], n - 1));
        }
        let mut w = [op as u8, 0, 0, 0];
        for (i, b) in banks.chars().enumerate() {
            w[i + 1] = reg(t[i + 1], b)?;
        }
        if op < 2 {
            let idx = u16::try_from(self.pool.len()).map_err(|_| "literal pool full")?;
            let frame = t[2].parse().map_err(|_| "invalid frame")?;
            let mut mm = [0; 3];
            for i in 0..3 {
                mm[i] = t[i + 3]
                    .parse()
                    .map_err(|_| "expected integer millimetres")?;
            }
            self.pool.push((frame, mm));
            w[2..].copy_from_slice(&idx.to_le_bytes());
        }
        Ok(w)
    }
}

#[derive(Default, Debug)]
pub struct Cpu {
    p: [Option<Point>; 16],
    v: [Option<Vector>; 16],
    d: [Option<Metres>; 16],
    memory: BTreeMap<Point, Point>,
    pc: usize,
}

fn same(a: u32, b: u32) -> Res<()> {
    if a == b {
        Ok(())
    } else {
        Err(format!("frame mismatch {a} vs {b}"))
    }
}
fn add(a: [i64; 3], b: [i64; 3], op: fn(i64, i64) -> Option<i64>) -> Res<[i64; 3]> {
    let mut result = [0; 3];
    for i in 0..3 {
        result[i] = op(a[i], b[i]).ok_or("coordinate overflow")?;
    }
    Ok(result)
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
    pub fn pc(&self) -> usize {
        self.pc
    }
    pub fn lookup(&self, address: Point) -> Option<Point> {
        self.memory.get(&address).copied()
    }

    /// Begin at instruction zero, preserving registers and memory.
    /// A fault leaves the machine at the failing instruction.
    pub fn run(
        &mut self,
        program: &Program,
        mut trace: impl FnMut(usize, [u8; 4], &str),
    ) -> Res<()> {
        self.pc = 0;
        while let Some(&word) = program.code.get(self.pc) {
            let desc = self
                .execute(word, program)
                .map_err(|e| format!("line {}, pc {}: {e}", program.lines[self.pc], self.pc))?;
            trace(self.pc, word, &desc);
            self.pc += 1;
        }
        Ok(())
    }
    fn execute(&mut self, w: [u8; 4], program: &Program) -> Res<String> {
        let [op, a, b, c] = w.map(usize::from);
        let p = |i: usize| self.p[i].ok_or_else(|| format!("uninitialized P{i}"));
        let val = match op {
            0 | 1 => {
                let (frame, mm) = program.pool[u16::from_le_bytes([w[2], w[3]]) as usize];
                if op == 0 {
                    self.p[a] = Some(Point { frame, mm });
                    format!("P{a} = F{frame} {mm:?} mm")
                } else {
                    self.v[a] = Some(Vector { frame, mm });
                    format!("V{a} = F{frame} {mm:?} mm")
                }
            }
            2 => {
                let (x, y) = (p(b)?, p(c)?);
                same(x.frame, y.frame)?;
                let mm = add(y.mm, x.mm, i64::checked_sub)?;
                self.v[a] = Some(Vector { frame: x.frame, mm });
                format!("V{a} = {mm:?} mm")
            }
            3 => {
                let x = p(b)?;
                let v = self.v[c].ok_or_else(|| format!("uninitialized V{c}"))?;
                same(x.frame, v.frame)?;
                let mm = add(x.mm, v.mm, i64::checked_add)?;
                self.p[a] = Some(Point { frame: x.frame, mm });
                format!("P{a} = F{} {mm:?} mm", x.frame)
            }
            4 => {
                let (x, y) = (p(b)?, p(c)?);
                same(x.frame, y.frame)?;
                let [dx, dy, dz] =
                    std::array::from_fn(|i| (i128::from(x.mm[i]) - i128::from(y.mm[i])) as f64);
                let metres = dx.hypot(dy).hypot(dz) / 1000.0;
                self.d[a] = Some(Metres(metres));
                format!("D{a} = {metres:.6} m")
            }
            5 => {
                let (address, value) = (p(a)?, p(b)?);
                same(address.frame, value.frame)?;
                self.memory.insert(address, value);
                format!("mem[P{a}] = P{b}")
            }
            6 => {
                let value = self.lookup(p(b)?).ok_or("unmapped coordinate")?;
                self.p[a] = Some(value);
                format!("P{a} = F{} {:?} mm", value.frame, value.mm)
            }
            _ => unreachable!("verified by assembler"),
        };
        Ok(format!("{:<7} {val}", ISA[op].0))
    }
}
