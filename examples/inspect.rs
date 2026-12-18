//! Write a standalone, offline trace viewer to stdout. Only CPU-generated
//! events enter the script. Source lines are escaped into a text node.
use geocpu::{Cpu, Program};
use std::fmt::Write as _;

const LIMIT: usize = 10_000;
const PAGE: &str = include_str!("inspect/view.html");

fn page(source: &str) -> Result<String, String> {
    let program = Program::assemble(source)?;
    if program.words().is_empty() {
        return Err("empty program".into());
    }
    let mut events = String::new();
    let mut last = [None; 16];
    Cpu::default().run_inspected(&program, LIMIT, |cpu, word, result| {
        let pc = cpu.pc();
        let line = program.source_line(pc).unwrap();
        let mut delta = String::new();
        for (i, saved) in last.iter_mut().enumerate() {
            let p = cpu.point(i);
            if *saved != p {
                // Subtract large origins with BigInt before converting to pixels.
                let value = p.unwrap();
                let [x, y, z] = value.mm;
                write!(delta, "[{i},{},\"{x}\",\"{y}\",\"{z}\"],", value.frame).unwrap();
                *saved = p;
            }
        }
        let bytes = word.map(|v| format!("{v:02X}")).join(" ");
        writeln!(events, "[{pc},{line},\"{bytes}\",{result:?},[{delta}]],").unwrap();
    })?;
    let text = source
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // The template doubles as a ready-to-open replay of walk.geo.
    let mut html = PAGE.to_string();
    for (begin, end, value) in [
        ("/*EVENTS*/", "/*END EVENTS*/", events),
        ("<!--SOURCE-->", "<!--END SOURCE-->", text),
    ] {
        let start = html.find(begin).unwrap() + begin.len();
        let stop = start + html[start..].find(end).unwrap();
        html.replace_range(start..stop, &value);
    }
    Ok(html)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let path = args
        .next()
        .ok_or("pass a .geo program and an optional output .html path")?;
    let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let html = page(&source)?;
    if let Some(output) = args.next() {
        use std::io::Write;
        if args.next().is_some() {
            return Err("too many arguments".into());
        }
        std::fs::File::create_new(output)
            .and_then(|mut f| f.write_all(html.as_bytes()))
            .map_err(|e| e.to_string())?;
    } else {
        println!("{html}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn included_demo_matches_live_execution() {
        let expected = super::page(include_str!("walk.geo")).unwrap();
        assert_eq!(
            super::PAGE.replace("\r\n", "\n"),
            expected.replace("\r\n", "\n")
        );
    }

    #[test]
    fn escape_source_and_limit_loops() {
        let html =
            super::page("# </pre><script>alert(1)</script>\nPOINT P0 1 4 5 6\nHALT").unwrap();
        assert!(!html.contains("<script>alert(1)"));
        assert!(html.contains("[0,2,\"00 00 00 00\""));
        assert!(super::page("again:\nJMP again")
            .unwrap_err()
            .contains("instruction limit"));
    }
}
