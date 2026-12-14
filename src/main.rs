use geocpu::{Cpu, Program};
fn main() -> Result<(), String> {
    let source = match std::env::args_os().nth(1) {
        Some(path) => std::fs::read_to_string(path).map_err(|e| e.to_string())?,
        None => include_str!("../demo.geo").to_owned(),
    };
    let program = Program::assemble(&source)?;
    Cpu::default().run(&program, |pc, w, desc| {
        println!("{pc:04}  {w:02X?}  {desc}")
    })
}
