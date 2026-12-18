//! `geheimnis` command-line driver.
//!
//! Usage: geheimnis build <file> [--target <t>] [--emit-ir=<stage>[,<stage>...]]
//!
//! Targets are wired in as their backends land (see the milestones in the plan).

use std::process::ExitCode;

const TARGETS: &[&str] = &["core", "machine", "tm", "tag", "cts", "rule110", "netlist", "life"];

struct Args {
    file: String,
    target: String,
    emit_ir: Vec<String>,
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut it = argv.iter();
    match it.next().map(String::as_str) {
        Some("build") => {}
        _ => return Err(usage()),
    }
    let mut file = None;
    let mut target = "rule110".to_string();
    let mut emit_ir = Vec::new();
    while let Some(a) = it.next() {
        if a == "--target" {
            target = it.next().ok_or("--target needs a value")?.clone();
        } else if let Some(v) = a.strip_prefix("--target=") {
            target = v.to_string();
        } else if let Some(v) = a.strip_prefix("--emit-ir=") {
            emit_ir.extend(v.split(',').map(str::to_string));
        } else if a.starts_with('-') {
            return Err(format!("unknown flag {a}\n{}", usage()));
        } else if file.is_none() {
            file = Some(a.clone());
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    if !TARGETS.contains(&target.as_str()) {
        return Err(format!("unknown target {target}; expected one of {}", TARGETS.join(", ")));
    }
    Ok(Args { file: file.ok_or_else(usage)?, target, emit_ir })
}

fn usage() -> String {
    format!(
        "usage: geheimnis build <file> [--target {}] [--emit-ir=<stage>,...]\n       geheimnis cts-run <file.cts> [steps]\n       geheimnis r110-reference [--rle [left_copies right_copies]]",
        TARGETS.join("|")
    )
}

/// `geheimnis cts-run <file.cts> [steps]`: run a cyclic tag system, printing each step.
fn cts_run(argv: &[String]) -> Result<(), String> {
    let file = argv.first().ok_or("usage: geheimnis cts-run <file.cts> [steps]")?;
    let steps: usize = argv.get(1).map(|s| s.parse().map_err(|e| format!("steps: {e}"))).transpose()?.unwrap_or(20);
    let src = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let cts = gh_cts::Cts::parse(&src).map_err(|e| e.to_string())?;
    let mut run = cts.run();
    println!("start: {}", gh_cts::bits_to_string(cts.tape.iter().copied()));
    for i in 0..steps {
        let Some(step) = run.next() else {
            println!("halted (empty tape) after {i} steps");
            break;
        };
        println!(
            "{i:4}: read {} (appendant {}) -> {}",
            step.read as u8,
            step.appendant,
            gh_cts::bits_to_string(run.tape().iter().copied())
        );
    }
    Ok(())
}

/// `geheimnis r110-reference [--rle [left_copies right_copies]]`: print the
/// published cyclic-tag construction as a pattern file or as Golly RLE.
fn r110_reference(argv: &[String]) -> Result<(), String> {
    let p = gh_rule110::reference::pattern();
    match argv.first().map(String::as_str) {
        None => print!("{}", p.to_text()),
        Some("--rle") => {
            let n = |i: usize, d: usize| argv.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
            print!("{}", p.to_rle(n(1, 2), n(2, 4)));
        }
        Some(a) => return Err(format!("unknown argument {a}")),
    }
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let tool = match argv.first().map(String::as_str) {
        Some("cts-run") => Some(cts_run(&argv[1..])),
        Some("r110-reference") => Some(r110_reference(&argv[1..])),
        _ => None,
    };
    if let Some(r) = tool {
        return match r {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        };
    }
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let _ctx = gh_pass::Ctx { emit_ir: args.emit_ir, ..Default::default() };
    let _source = match std::fs::read_to_string(&args.file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {}: {e}", args.file);
            return ExitCode::FAILURE;
        }
    };
    eprintln!("target `{}` is not implemented yet (M0 skeleton)", args.target);
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn parses_flags() {
        let p = parse_args(&a("build x.gh --target life --emit-ir=core,machine")).unwrap();
        assert_eq!(p.file, "x.gh");
        assert_eq!(p.target, "life");
        assert_eq!(p.emit_ir, vec!["core", "machine"]);
    }

    #[test]
    fn rejects_bad_target() {
        assert!(parse_args(&a("build x.gh --target=nes")).is_err());
    }
}
