// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `geheimnis` command-line driver.
//!
//! ```text
//! geheimnis build <file> [--target <t>] [--emit-ir=<stage>,...] [--rle] [--idle <n>]
//!                        [--inputs <bits>] [-o <out>]
//! geheimnis cts-run <file.cts> [steps]
//! geheimnis r110-halt <file.cts> <generations> [--idle <n>]
//! geheimnis life-check <file.net|file.lisp>
//! geheimnis run <file.lisp> [inputs...] [--fuel <n>]
//! ```
//!
//! Wired up so far: `.lisp` source with `--target ast|netlist|life`, `.cts` input with
//! `--target cts|rule110`, and `.net` (netlist) input with `--target netlist|life`. Other targets land with their
//! backends (see the plan's milestones).

use gh_pass::{run_checked, Ctx, Ir};
use std::process::ExitCode;

const TARGETS: &[&str] = &["ast", "core", "machine", "tm", "tag", "cts", "rule110", "netlist", "life"];

#[derive(Debug)]
struct Args {
    file: String,
    target: String,
    emit_ir: Vec<String>,
    rle: bool,
    idle: usize,
    inputs: Option<String>,
    out: Option<String>,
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
    let (mut rle, mut idle, mut out, mut inputs) = (false, 0, None, None);
    while let Some(a) = it.next() {
        let mut value = |flag: &str| it.next().cloned().ok_or(format!("{flag} needs a value"));
        if a == "--target" {
            target = value("--target")?;
        } else if let Some(v) = a.strip_prefix("--target=") {
            target = v.to_string();
        } else if let Some(v) = a.strip_prefix("--emit-ir=") {
            emit_ir.extend(v.split(',').map(str::to_string));
        } else if a == "--rle" {
            rle = true;
        } else if a == "--idle" {
            idle = value("--idle")?.parse().map_err(|e| format!("--idle: {e}"))?;
        } else if a == "--inputs" {
            inputs = Some(value("--inputs")?);
        } else if a == "-o" {
            out = Some(value("-o")?);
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
    Ok(Args { file: file.ok_or_else(usage)?, target, emit_ir, rle, idle, inputs, out })
}

fn usage() -> String {
    format!(
        "usage: geheimnis build <file> [--target {}] [--emit-ir=<stage>,...] [--rle] [--idle <n>] [--inputs <bits>] [-o <out>]\n\
         \x20      geheimnis cts-run <file.cts> [steps]\n\
         \x20      geheimnis r110-halt <file.cts> <generations> [--idle <n>]\n\
         \x20      geheimnis life-check <file.net|file.lisp>\n\
         \x20      geheimnis run <file.lisp> [inputs...] [--fuel <n>]\n\n\
         Geheimnis is free software under the GNU AGPL v3 or later, with ABSOLUTELY NO WARRANTY.\n\
         See the LICENSE file that came with its source code.",
        TARGETS.join("|")
    )
}

fn read_cts(file: &str) -> Result<gh_cts::Cts, String> {
    let src = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    gh_cts::Cts::parse(&src).map_err(|e| e.to_string())
}

fn read_netlist(file: &str) -> Result<gh_netlist::Netlist, String> {
    let src = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    gh_netlist::Netlist::parse(&src).map_err(|e| e.to_string())
}

fn parse_bits(s: &str, n: usize) -> Result<Vec<bool>, String> {
    let bits: Vec<bool> = s.chars().filter(|c| *c == '0' || *c == '1').map(|c| c == '1').collect();
    if bits.len() != n {
        return Err(format!("--inputs needs {n} bits, got {s:?}"));
    }
    Ok(bits)
}

/// Netlist (from a `.net` file or compiled from Lisp) to `--target netlist|life`.
fn build_netlist(args: Args, n: gh_netlist::Netlist) -> Result<(), String> {
    let mut ctx = Ctx { emit_ir: args.emit_ir, ..Default::default() };
    let output = match args.target.as_str() {
        "netlist" => n.pretty(),
        "life" => {
            let k = n.inputs.len();
            let bits = match &args.inputs {
                Some(s) => parse_bits(s, k)?,
                None => vec![true; k],
            };
            let c = run_checked(&gh_life::NetlistToLife, n, &mut ctx).map_err(|e| e.to_string())?;
            let mut header = String::new();
            for (name, b) in c.inputs.iter().zip(&bits) {
                header.push_str(&format!("#C input {name} = {}\n", *b as u8));
            }
            for p in &c.probes {
                header.push_str(&format!("#C output {} read in x {}..{}, y {}..{}\n", p.name, p.rect.x0, p.rect.x1, p.rect.y0, p.rect.y1));
            }
            header.push_str(&format!("#C outputs are valid after {} generations\n", c.settle));
            header + &c.to_rle(&bits)
        }
        t => return Err(format!("target {t} is not implemented yet for netlists (use netlist or life)")),
    };
    for (stage, dump) in &ctx.dumps {
        eprintln!("== {stage} ==\n{}", dump.chars().take(2000).collect::<String>());
    }
    write_output(args.out, output)
}

fn write_output(out: Option<String>, output: String) -> Result<(), String> {
    match out {
        Some(path) => std::fs::write(&path, output).map_err(|e| format!("cannot write {path}: {e}")),
        None => {
            print!("{output}");
            Ok(())
        }
    }
}

/// Compile a Lisp program to a netlist, rendering errors against the source.
fn lisp_netlist(p: &gh_syntax::Program) -> Result<gh_netlist::Netlist, String> {
    use std::io::IsTerminal;
    p.to_netlist(gh_syntax::circuit::FUEL).map_err(|d| d.render(std::io::stderr().is_terminal()))
}

/// `geheimnis life-check <file.net|file.lisp>`: compile to Life and compare the
/// simulated truth table with the netlist interpreter (and, for Lisp, with the
/// Lisp interpreter run on T/NIL inputs).
fn life_check(argv: &[String]) -> Result<(), String> {
    let file = argv.first().ok_or("usage: geheimnis life-check <file.net|file.lisp>")?;
    let lisp = if file.ends_with(".lisp") { Some(read_lisp(file)?) } else { None };
    let n = match &lisp {
        Some(p) => lisp_netlist(p)?,
        None => read_netlist(file)?,
    };
    let c = gh_life::compile(&n).map_err(|e| e.to_string())?;
    let r = c.bbox();
    println!("{} parts, {}x{} cells, outputs valid after {} generations", c.parts.len(), r.x1 - r.x0 + 1, r.y1 - r.y0 + 1, c.settle);
    println!("{} -> {}", n.inputs.join(" "), n.outputs.join(" "));
    let k = n.inputs.len();
    let mut ok = true;
    for i in 0..1u64 << k {
        let bits: Vec<bool> = (0..k).map(|j| i >> (k - 1 - j) & 1 == 1).collect();
        let (life, mut want) = (c.run(&bits), n.eval(&bits).map_err(|e| e.to_string())?);
        if let Some(p) = &lisp {
            let args: Vec<gh_syntax::Arg> = bits.iter().map(|&b| gh_syntax::Arg::Bool(b)).collect();
            let v = p.run(&args, gh_syntax::circuit::FUEL).map_err(|d| d.to_string())?;
            let lisp_bits: Vec<bool> = v.observe()?.iter().map(|&x| x == 1).collect();
            if lisp_bits != want {
                println!("netlist disagrees with the Lisp interpreter on {bits:?}");
                want = lisp_bits;
                ok = false;
            }
        }
        let show = |v: &[bool]| v.iter().map(|&b| if b { '1' } else { '0' }).collect::<String>();
        println!("{} -> {} {}", show(&bits), show(&life), if life == want { "ok" } else { "MISMATCH" });
        ok &= life == want;
    }
    if ok { Ok(()) } else { Err("simulation disagrees with the netlist".into()) }
}

/// Load a source program, rendering any errors against the source.
fn read_lisp(file: &str) -> Result<gh_syntax::Program, String> {
    use std::io::IsTerminal;
    let src = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    gh_syntax::load(file, &src).map_err(|d| d.render(std::io::stderr().is_terminal()))
}

fn build_lisp(args: Args) -> Result<(), String> {
    let p = read_lisp(&args.file)?;
    let output = match args.target.as_str() {
        "ast" => p.pretty(),
        "netlist" | "life" => {
            let n = lisp_netlist(&p)?;
            return build_netlist(args, n);
        }
        t => return Err(format!("target {t} is not implemented yet for .lisp input (use ast, netlist or life)")),
    };
    write_output(args.out, output)
}

/// `geheimnis run <file.lisp> [inputs...] [--fuel n]`: run `main` in the reference interpreter.
fn run_lisp(argv: &[String]) -> Result<(), String> {
    use std::io::IsTerminal;
    let usage = "usage: geheimnis run <file.lisp> [inputs...] [--fuel <n>]";
    let file = argv.first().ok_or(usage)?;
    let mut fuel = 1_000_000_000u64;
    let mut inputs = Vec::new();
    let mut it = argv[1..].iter();
    while let Some(a) = it.next() {
        if a == "--fuel" {
            fuel = it.next().ok_or(usage)?.parse().map_err(|e| format!("--fuel: {e}"))?;
        } else {
            inputs.push(a.parse::<gh_syntax::Arg>().map_err(|e| format!("{e}\n{usage}"))?);
        }
    }
    let p = read_lisp(file)?;
    let v = p.run(&inputs, fuel).map_err(|d| d.render(std::io::stderr().is_terminal()))?;
    println!("{v}");
    Ok(())
}

fn build(args: Args) -> Result<(), String> {
    if args.file.ends_with(".lisp") {
        return build_lisp(args);
    }
    if args.file.ends_with(".net") {
        let n = read_netlist(&args.file)?;
        return build_netlist(args, n);
    }
    if !args.file.ends_with(".cts") {
        return Err(format!("unsupported input {} (expected .lisp, .cts or .net)", args.file));
    }
    let cts = read_cts(&args.file)?;
    let mut ctx = Ctx { emit_ir: args.emit_ir, ..Default::default() };
    let output = match args.target.as_str() {
        "cts" => cts.pretty(),
        "rule110" => {
            let pass = gh_rule110::CtsToRule110 {
                options: gh_rule110::Options { idle_cycles: args.idle, ..Default::default() },
            };
            let p = run_checked(&pass, cts, &mut ctx).map_err(|e| e.to_string())?;
            if args.rle {
                p.to_rle(1, 1)
            } else {
                p.to_text()
            }
        }
        t => return Err(format!("target {t} is not implemented yet for .cts input")),
    };
    for (stage, dump) in &ctx.dumps {
        eprintln!("== {stage} ==\n{}", dump.chars().take(2000).collect::<String>());
    }
    write_output(args.out, output)
}

/// `geheimnis cts-run <file.cts> [steps]`: run a cyclic tag system, printing each step.
fn cts_run(argv: &[String]) -> Result<(), String> {
    let file = argv.first().ok_or("usage: geheimnis cts-run <file.cts> [steps]")?;
    let steps: usize =
        argv.get(1).map(|s| s.parse().map_err(|e| format!("steps: {e}"))).transpose()?.unwrap_or(20);
    let cts = read_cts(file)?;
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

/// `geheimnis r110-halt <file.cts> <generations> [--idle <n>]`: compile to
/// Rule 110, simulate, and report whether the halting signature appears.
fn r110_halt(argv: &[String]) -> Result<(), String> {
    let usage = "usage: geheimnis r110-halt <file.cts> <generations> [--idle <n>]";
    let file = argv.first().ok_or(usage)?;
    let gens: u64 = argv.get(1).ok_or(usage)?.parse().map_err(|e| format!("generations: {e}"))?;
    let idle = match argv.get(2).map(String::as_str) {
        Some("--idle") => argv.get(3).ok_or(usage)?.parse().map_err(|e| format!("--idle: {e}"))?,
        Some(a) => return Err(format!("unexpected argument {a}\n{usage}")),
        None => 0,
    };
    let cts = read_cts(file)?;
    let opts = gh_rule110::Options { idle_cycles: idle, ..Default::default() };
    let p = gh_rule110::compile(&cts, &opts).map_err(|e| e.to_string())?;
    match gh_rule110::decode::find_halt(&p, gens, gens as usize + p.center.len()) {
        Some(h) => println!("halted: signature at generation {} (cell {})", h.generation, h.position),
        None => println!("no halt within {gens} generations"),
    }
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let result = match argv.first().map(String::as_str) {
        Some("cts-run") => cts_run(&argv[1..]),
        Some("r110-halt") => r110_halt(&argv[1..]),
        Some("life-check") => life_check(&argv[1..]),
        Some("run") => run_lisp(&argv[1..]),
        _ => parse_args(&argv).and_then(build),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn parses_flags() {
        let p = parse_args(&a("build x.cts --target life --emit-ir=core,machine --rle --idle 3 -o y")).unwrap();
        assert_eq!(p.file, "x.cts");
        assert_eq!(p.target, "life");
        assert_eq!(p.emit_ir, vec!["core", "machine"]);
        assert!(p.rle);
        assert_eq!(p.idle, 3);
        assert_eq!(p.out.as_deref(), Some("y"));
    }

    #[test]
    fn rejects_bad_target() {
        assert!(parse_args(&a("build x.gh --target=nes")).is_err());
    }
}
