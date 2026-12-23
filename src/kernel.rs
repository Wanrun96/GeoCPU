//! A checked straight-line compiler. Constant register reads are resolved
//! once. P0 and the sixteen flag columns are the only per-point state.
use crate::{
    alu::same,
    program::{Op, ISA},
    BatchPlan, Cpu, PointBlock, Program, Res,
};

impl Op {
    pub(crate) fn logic(self, a: bool, b: bool) -> bool {
        match self {
            Op::And => a & b,
            Op::Or => a | b,
            Op::Xor => a ^ b,
            Op::Not => !a,
            _ => unreachable!("boolean opcode"),
        }
    }
}

#[derive(Clone, Debug)]
struct Stage {
    word: [u8; 4],
    spatial: Option<BatchPlan>,
}

/// An immutable program for one distance or a sequence of masks and logic.
#[derive(Clone, Debug)]
pub struct Kernel {
    stages: Vec<Stage>,
    frame: u32,
}

impl Kernel {
    pub fn compile(program: &Program) -> Res<Self> {
        let mut constants = Cpu::default();
        let mut stages = Vec::new();
        let mut initialized = [false; 16];
        let mut frame = None;
        for (pc, &word) in program.words().iter().enumerate() {
            let [code, dst, x, y] = word.map(usize::from);
            let (op, name, _) = ISA[code];
            let line = program.line(pc);
            let error = |msg: &str| format!("line {line}: {name} {msg}");
            let spatial = match op {
                Op::Point | Op::Radius | Op::Bound => {
                    if !stages.is_empty() || (op == Op::Point && dst == 0) {
                        return Err(error(
                            "must be constant setup before the kernel, P0 is reserved for input",
                        ));
                    }
                    constants.execute(word, program).map_err(|e| error(&e))?;
                    continue;
                }
                Op::And | Op::Or | Op::Xor | Op::Not => {
                    if !initialized[x] || (op != Op::Not && !initialized[y]) {
                        return Err(error("reads an uninitialized flag"));
                    }
                    None
                }
                Op::Dist | Op::Inside | Op::Within => {
                    if op == Op::Dist && (!stages.is_empty() || pc + 1 != program.words().len()) {
                        return Err(error("must be the only batch operation"));
                    }
                    let plan = BatchPlan::resolve(&constants, word, line)?;
                    if let Some(id) = frame {
                        same(id, plan.frame()).map_err(|e| error(&e))?
                    }
                    frame = Some(plan.frame());
                    Some(plan)
                }
                _ => return Err(error("is not a batch operation")),
            };
            initialized[dst] = true;
            stages.push(Stage { word, spatial });
        }
        Ok(Self {
            stages,
            frame: frame.ok_or("empty batch program or missing spatial operation")?,
        })
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Encode 256-bit predicate words, most significant byte first, for
    /// rtl/geo_core.sv. All coordinates must fit one signed 32-bit tile.
    pub fn fpga_words(&self, origin: crate::Point) -> Res<Vec<[u8; 32]>> {
        same(self.frame, origin.frame)?;
        if self.stages.len() > 16 {
            return Err("FPGA program exceeds 16 instructions".into());
        }
        let relative = |mm| {
            crate::batch::offsets(
                origin,
                crate::Point {
                    frame: self.frame,
                    mm,
                },
            )
            .ok_or("FPGA constant outside signed 32-bit offsets")
        };
        let mut words = Vec::with_capacity(self.stages.len());
        for stage in &self.stages {
            let mut word = [0u8; 32];
            word[..2].copy_from_slice(&stage.word[..2]);
            match stage.spatial {
                Some(BatchPlan::Distance(_)) => return Err("FPGA requires a mask program".into()),
                Some(plan) => {
                    let (a, b, r) = match plan {
                        BatchPlan::Inside(bounds) => {
                            (relative(bounds.min_mm)?, relative(bounds.max_mm)?, 0)
                        }
                        BatchPlan::Within(center, r) => (relative(center.mm)?, [0; 3], r.0),
                        _ => unreachable!(),
                    };
                    for (dst, x) in word[4..28]
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(a.into_iter().chain(b))
                    {
                        *dst = x.to_be_bytes();
                    }
                    word[28..].copy_from_slice(&r.to_be_bytes());
                }
                None => word[2..4].copy_from_slice(&stage.word[2..]),
            }
            words.push(word);
        }
        Ok(words)
    }
    pub fn is_distance(&self) -> bool {
        matches!(self.single(), Some(BatchPlan::Distance(_)))
    }
    pub(crate) fn single(&self) -> Option<BatchPlan> {
        match self.stages.as_slice() {
            [op] => op.spatial,
            _ => None,
        }
    }

    pub fn distances_into(&self, points: &PointBlock, out: &mut [f64]) -> Res<()> {
        self.single()
            .ok_or("expected distance kernel")?
            .distances_into(points, out)
    }

    /// The last instruction's destination is the result. Every used flag
    /// register occupies one byte per point of the current block.
    pub fn mask_into(&self, points: &PointBlock, out: &mut [u8]) -> Res<()> {
        if let Some(plan) = self.single() {
            return plan.mask_into(points, out);
        }
        same(self.frame, points.origin().frame)?;
        if out.len() != points.len() {
            return Err("output length differs from block length".into());
        }
        let mut regs: [Vec<u8>; 16] = std::array::from_fn(|_| vec![]);
        let mut result = 0;
        for stage in &self.stages {
            let [code, dst, x, y] = stage.word.map(usize::from);
            result = dst;
            regs[dst].resize(points.len(), 0);
            if let Some(plan) = stage.spatial {
                plan.mask_into(points, &mut regs[dst])?;
            } else {
                let op = ISA[code].0;
                for i in 0..points.len() {
                    let a = regs[x][i] != 0;
                    let b = op != Op::Not && regs[y][i] != 0;
                    regs[dst][i] = u8::from(op.logic(a, b));
                }
            }
        }
        out.copy_from_slice(&regs[result]);
        Ok(())
    }
}
