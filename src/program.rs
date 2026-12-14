use crate::{Degrees, Res};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Point,
    Vector,
    Delta,
    Move,
    Dist,
    Store,
    Load,
    Angle,
    Midpoint,
    AngleBetween,
    Cross,
    Normal,
    Slope,
    Aspect,
    Rotate,
    Bound,
    Inside,
    Near,
    Inclination,
    Plane,
}

// Wire opcode = row index. New encodings are appended to preserve existing programs.
pub(crate) const ISA: &[(Op, &str, &str)] = &[
    (Op::Point, "POINT", "P"),           // 00 + frame x y z
    (Op::Vector, "VECTOR", "V"),         // 01 + frame x y z
    (Op::Delta, "DELTA", "VPP"),         // 02
    (Op::Move, "MOVE", "PPV"),           // 03, also GMOVE
    (Op::Dist, "DIST", "DPP"),           // 04, also GDIST
    (Op::Store, "STORE", "PP"),          // 05
    (Op::Load, "LOAD", "PP"),            // 06
    (Op::Angle, "ANGLE", "A"),           // 07 + degrees
    (Op::Midpoint, "GMID", "PPP"),       // 08
    (Op::AngleBetween, "GANGLE", "AVV"), // 09
    (Op::Cross, "GCROSS", "CVV"),        // 0A
    (Op::Normal, "GNORMAL", "NC"),       // 0B
    (Op::Slope, "GSLOPE", "AN"),         // 0C
    (Op::Aspect, "GASPECT", "AN"),       // 0D
    (Op::Rotate, "GROTATE", "VVVA"),     // 0E
    (Op::Bound, "GBOUND", "BPP"),        // 0F
    (Op::Inside, "GINSIDE", "FPB"),      // 10
    (Op::Near, "GNEAR", "PP"),           // 11
    (Op::Inclination, "GSLOPE", "APP"),  // 12
    (Op::Plane, "GNORMAL", "NPPP"),      // 13
];

#[derive(Debug, Clone, Copy)]
pub(crate) enum Literal {
    Xyz(u32, [i64; 3]),
    Angle(Degrees),
}

/// Verified instructions plus the literal pool and diagnostic source map.
#[derive(Debug)]
pub struct Program {
    code: Vec<[u8; 4]>,
    pool: Vec<Literal>,
    lines: Vec<usize>,
}

fn reg(s: &str, bank: char) -> Res<u8> {
    s.strip_prefix(bank)
        .and_then(|v| v.parse::<u8>().ok())
        .filter(|&i| i < 16)
        .ok_or_else(|| format!("expected {bank}0..{bank}15, got {s}"))
}

fn arity(op: Op, banks: &str) -> usize {
    match op {
        Op::Point | Op::Vector => 5,
        Op::Angle => 2,
        _ => banks.len(),
    }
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

    /// The literal pool is also required to execute these words.
    pub fn words(&self) -> &[[u8; 4]] {
        &self.code
    }

    pub(crate) fn line(&self, pc: usize) -> usize {
        self.lines[pc]
    }

    pub(crate) fn literal(&self, word: [u8; 4]) -> Literal {
        self.pool[u16::from_le_bytes([word[2], word[3]]) as usize]
    }

    fn encode(&mut self, t: &[&str]) -> Res<[u8; 4]> {
        let mnemonic = match t[0] {
            "GMOVE" => "MOVE",
            "GDIST" => "DIST",
            s => s,
        };
        let spec = ISA
            .iter()
            .enumerate()
            .find(|(_, (op, name, banks))| *name == mnemonic && t.len() - 1 == arity(*op, banks));
        let Some((code, &(op, _, banks))) = spec else {
            let counts: Vec<_> = ISA
                .iter()
                .filter(|(_, name, _)| *name == mnemonic)
                .map(|(op, _, banks)| arity(*op, banks).to_string())
                .collect();
            return if counts.is_empty() {
                Err(format!("unknown opcode {}", t[0]))
            } else {
                Err(format!("{} expects {} operands", t[0], counts.join(" or ")))
            };
        };
        let mut word = [code as u8, 0, 0, 0];
        for (i, bank) in banks.chars().enumerate() {
            let index = reg(t[i + 1], bank)?;
            // Four-register forms pack operands 3 and 4 into the last byte.
            if i == 3 {
                word[3] |= index << 4;
            } else {
                word[i + 1] = index;
            }
        }
        let literal = match op {
            Op::Point | Op::Vector => {
                let frame = t[2].parse().map_err(|_| "invalid frame")?;
                let mut mm = [0; 3];
                for i in 0..3 {
                    mm[i] = t[i + 3]
                        .parse()
                        .map_err(|_| "expected integer millimetres")?;
                }
                Literal::Xyz(frame, mm)
            }
            Op::Angle => {
                let angle = t[2]
                    .parse::<f64>()
                    .map_err(|_| "expected angle in degrees")?;
                if !angle.is_finite() {
                    return Err("non-finite angle".into());
                }
                Literal::Angle(Degrees(angle))
            }
            _ => return Ok(word),
        };
        let index = u16::try_from(self.pool.len()).map_err(|_| "literal pool full")?;
        self.pool.push(literal);
        word[2..].copy_from_slice(&index.to_le_bytes());
        Ok(word)
    }
}
