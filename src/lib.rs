//! GeoCPU is a virtual machine for typed operations on Cartesian coordinates.
//! [GeoAlu] exposes the same spatial operations to Rust without the interpreter.
//!
//! ```
//! use geocpu::{Cpu, Program};
//! let plane = Program::assemble("POINT P0 1 0 0 20000\n\
//!     POINT P1 1 6000 0 17000\n\
//!     POINT P2 1 0 8000 20000\n\
//!     GNORMAL N0 P0 P1 P2\nGSLOPE A0 N0\nGASPECT A1 N0")?;
//! let mut cpu = Cpu::default();
//! cpu.run_quiet(&plane)?;
//! assert!((cpu.angle(0).unwrap().0 - 26.565051).abs() < 1e-6);
//! assert_eq!(cpu.angle(1).unwrap().0, 90.0);
//! # Ok::<(), String>(())
//! ```
#![forbid(unsafe_code)]

mod alu;
mod batch;
mod building;
mod cpu;
mod ground;
mod kernel;
mod memory;
mod program;
mod robust;
mod roof;
mod surface;

pub use alu::{AreaVector, Bounds, Degrees, GeoAlu, Metres, Normal, Point, Radius, Vector};
pub use batch::{BatchOutput, BatchPlan, PointBlock};
pub use building::Building;
pub use cpu::Cpu;
pub use ground::{GroundModel, SurfaceClass};
pub use kernel::Kernel;
pub use memory::{GeoRam, ReadFrame};
pub use program::Program;
pub use robust::Consensus;
pub use roof::{Roof, RoofOptions, RoofSample, Seam, SeamKind, Survey};
pub use surface::PlaneFit;

type Res<T> = Result<T, String>;
