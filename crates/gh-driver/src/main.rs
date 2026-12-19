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
//! geheimnis life-check <file.net|file.lisp> [--entry <fn>]
//! geheimnis run <file.lisp> [args...] [--entry <fn>]
//! geheimnis fpga info|run|check <file.net|file.lisp> [args...] [--entry <fn>] (--port <dev> | --sim)
//! geheimnis machine run <file.lisp|file.net> [--entry <fn>] (--netlist | --life | --sim | --port <dev>)
//!                       [--trace] [--ticks <n>]
//! ```
//!
//! `machine run` runs a `defmachine` tick after tick: keys typed go to its
//! input queue (port 0) and the bytes it sends to port 0 are printed, while
//! it keeps running. `--netlist` evaluates the step function directly,
//! `--life` simulates it in Game of Life in software, `--sim` and `--port`
//! run it on the Life computer.
//!
//! `fpga` runs a circuit compiled to Game of Life on the Life computer (see
//! `gh-fpga` and `hw/`): on the board through its serial port, or on its
//! Verilator model with `--sim` (built by `hw/build.sh sim`).
//!
//! `.lisp` programs are Common Lisp, run by an installed ECL or SBCL (see
//! `gh-lisp`); `--entry` picks the function compiled (default `main`).
//!
//! Wired up so far: `.lisp` source with `--target netlist|life`, `.cts` input with
//! `--target cts|rule110`, and `.net` (netlist) input with `--target netlist|life`. Other targets land with their
//! backends (see the plan's milestones).

use gh_pass::{run_checked, Ctx, Ir};
use std::process::ExitCode;

const TARGETS: &[&str] = &["core", "machine", "tm", "tag", "cts", "rule110", "netlist", "life"];

#[derive(Debug)]
struct Args {
    file: String,
    target: String,
    emit_ir: Vec<String>,
    rle: bool,
    idle: usize,
    inputs: Option<String>,
    entry: String,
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
    let mut entry = "main".to_string();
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
        } else if a == "--entry" {
            entry = value("--entry")?;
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
    Ok(Args { file: file.ok_or_else(usage)?, target, emit_ir, rle, idle, inputs, entry, out })
}

fn usage() -> String {
    format!(
        "usage: geheimnis build <file> [--target {}] [--emit-ir=<stage>,...] [--rle] [--idle <n>] [--inputs <bits>] [--entry <fn>] [-o <out>]\n\
         \x20      geheimnis cts-run <file.cts> [steps]\n\
         \x20      geheimnis r110-halt <file.cts> <generations> [--idle <n>]\n\
         \x20      geheimnis life-check <file.net|file.lisp> [--entry <fn>]\n\
         \x20      geheimnis run <file.lisp> [args...] [--entry <fn>]\n\
         \x20      geheimnis fpga info (--port <dev> | --sim)\n\
         \x20      geheimnis fpga run <file.net|file.lisp> <t|nil>... [--entry <fn>] (--port <dev> | --sim)\n\
         \x20      geheimnis fpga check <file.net|file.lisp> [--entry <fn>] (--port <dev> | --sim)\n\
         \x20      geheimnis machine run <file.lisp|file.net> [--entry <fn>] (--netlist | --life | --sim | --port <dev>) [--trace] [--ticks <n>]\n\n\
         .lisp programs are Common Lisp, run by ECL or SBCL ($GEHEIMNIS_LISP, else ecl, else sbcl);\n\
         --entry picks the function to compile or run (default main).\n\
         fpga runs the Game of Life circuit on the Life computer: an FPGA on serial port <dev>,\n\
         or its simulation (hw/build.sh sim; $GEHEIMNIS_FPGA_SIM names another).\n\n\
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

/// Compile function `entry` of a Lisp program to a netlist.
fn lisp_netlist(file: &str, entry: &str) -> Result<gh_netlist::Netlist, String> {
    let src = read_source(file)?;
    let lisp = gh_lisp::Lisp::find()?;
    Ok(lisp.netlist(&src, entry).map_err(|e| format!("{file}: {e}"))?.netlist)
}

fn read_source(file: &str) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))
}

/// `--entry <fn>` among `argv`, and the other arguments.
fn take_entry(argv: &[String]) -> Result<(String, Vec<String>), String> {
    let (mut entry, mut rest) = ("main".to_string(), Vec::new());
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        if a == "--entry" {
            entry = it.next().ok_or("--entry needs a function name")?.clone();
        } else {
            rest.push(a.clone());
        }
    }
    Ok((entry, rest))
}

/// Bits from a printed Lisp value: T, NIL, or a list of them.
fn printed_bits(v: &str) -> Option<Vec<bool>> {
    let inner = v.trim().strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(v.trim());
    inner
        .split_whitespace()
        .map(|w| match w {
            "T" => Some(true),
            "NIL" => Some(false),
            _ => None,
        })
        .collect()
}

/// The terminal in raw mode (keys arrive one by one, unechoed) while alive.
struct RawTerminal(Option<String>);

impl RawTerminal {
    fn new() -> RawTerminal {
        use std::io::IsTerminal;
        let stty = |args: &[&str]| -> Option<String> {
            let tty = std::fs::File::open("/dev/tty").ok()?;
            let out = std::process::Command::new("stty").args(args).stdin(tty).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        if !std::io::stdin().is_terminal() {
            return RawTerminal(None);
        }
        let saved = stty(&["-g"]);
        if saved.is_some() {
            stty(&["raw", "-echo"]);
        }
        RawTerminal(saved)
    }

    fn raw(&self) -> bool {
        self.0.is_some()
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        if let (Some(saved), Ok(tty)) = (&self.0, std::fs::File::open("/dev/tty")) {
            let _ = std::process::Command::new("stty").arg(saved).stdin(tty).status();
        }
    }
}

/// `geheimnis machine run …`: a defmachine, tick after tick, with the
/// terminal as its port 0.
fn machine(argv: &[String]) -> Result<(), String> {
    use gh_fpga::machine::{self as m, Machine};
    use std::io::{Read, Write};
    const USE: &str = "usage: geheimnis machine run <file.lisp|file.net> [--entry <fn>] (--netlist | --life | --sim | --port <dev>) [--trace] [--ticks <n>]";
    let (entry, rest) = take_entry(argv)?;
    let (mut backend, mut port, mut trace, mut ticks, mut files) = (None, None, false, None, vec![]);
    let mut it = rest.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--netlist" | "--life" | "--sim" => backend = Some(a[2..].to_string()),
            "--port" => {
                backend = Some("port".into());
                port = Some(it.next().ok_or("--port needs a serial device")?);
            }
            "--trace" => trace = true,
            "--ticks" => ticks = Some(it.next().and_then(|n| n.parse::<u64>().ok()).ok_or("--ticks needs a number")?),
            _ => files.push(a),
        }
    }
    let ([what, file], Some(backend)) = (files.as_slice(), backend) else { return Err(USE.into()) };
    if what != "run" {
        return Err(USE.into());
    }
    let annotated = if file.ends_with(".lisp") {
        let src = read_source(file)?;
        gh_lisp::Lisp::find()?.netlist(&src, &entry).map_err(|e| format!("{file}: {e}"))?
    } else {
        gh_netlist::Annotated::parse(&read_source(file)?).map_err(|e| e.to_string())?
    };
    let layout = m::Layout::new(&annotated)?;
    // In Life, outputs that are always 0 need no circuit.
    let (live_netlist, live_layout) = layout.prune(&annotated.netlist)?;
    let circuit = || -> Result<gh_life::LifeCircuit, String> {
        let c = gh_life::compile(&live_netlist).map_err(|e| e.to_string())?;
        let r = c.bbox();
        eprintln!(
            "{file}: {}x{} cells, {} generations a tick",
            r.x1 - r.x0 + 1,
            r.y1 - r.y0 + 1,
            c.settle + gh_fpga::SAMPLE as u64
        );
        Ok(c)
    };
    let mut machine: Box<dyn Machine> = match backend.as_str() {
        "netlist" => Box::new(m::SoftMachine::new(m::NetlistCore::new(annotated.netlist.clone(), layout.clone()), &layout)),
        "life" => Box::new(m::SoftMachine::new(m::LifeCore::new(&circuit()?, live_layout.clone()), &layout)),
        _ => {
            let fpga = match port {
                Some(p) => gh_fpga::Fpga::serial(&p)?,
                None => gh_fpga::Fpga::sim(&gh_fpga::default_sim())?,
            };
            let image = gh_fpga::MachineImage::new(&circuit()?, live_layout.clone());
            eprintln!(
                "{} words of grid, {} entries (the board holds 49152 words and 1024 entries)",
                image.grid.width.div_ceil(64) * image.grid.height,
                image.entries.len()
            );
            Box::new(gh_fpga::FpgaMachine::start(fpga, &image, &[])?)
        }
    };

    let term = RawTerminal::new();
    if term.raw() {
        eprint!("running; type to send bytes to port 0, Ctrl-C to stop\r\n");
    }
    // Keys, read on their own thread so the machine never waits for them.
    let (keys_tx, keys) = std::sync::mpsc::channel::<Option<u8>>();
    std::thread::spawn(move || {
        let mut b = [0u8];
        while std::io::stdin().read(&mut b).is_ok_and(|n| n == 1) {
            if keys_tx.send(Some(b[0])).is_err() {
                return;
            }
        }
        let _ = keys_tx.send(None);
    });
    let nl = if term.raw() { "\r\n" } else { "\n" };
    let mut waiting: std::collections::VecDeque<u8> = Default::default();
    let (mut eof, mut queued, mut after_eof) = (false, 0u64, 0);
    let mut stdout = std::io::stdout();
    loop {
        while let Ok(k) = keys.try_recv() {
            match k {
                Some(3) if term.raw() => return Ok(()), // Ctrl-C
                Some(4) if term.raw() => eof = true,    // Ctrl-D
                Some(b) => waiting.push_back(if term.raw() && b == b'\r' { b'\n' } else { b }),
                None => eof = true,
            }
        }
        while let Some(&b) = waiting.front() {
            if !machine.send(m::TERMINAL, b)? {
                break; // the queue is full: again next tick
            }
            waiting.pop_front();
            queued += 1;
        }
        let t = machine.tick()?;
        if t.sinks >> m::TAKE & 1 == 1 && queued > 0 {
            queued -= 1;
        }
        if trace {
            let mut at = 0;
            let regs: Vec<String> = layout
                .registers
                .iter()
                .map(|r| {
                    let v = t.registers() >> at & ((1u64 << r.width) - 1);
                    at += r.width;
                    format!("{}={v}", r.name)
                })
                .collect();
            eprint!("[tick {}] {}{nl}", t.n, regs.join(" "));
        }
        if let Some((p, b)) = t.output() {
            if p == m::TERMINAL {
                if b == b'\n' {
                    let _ = stdout.write_all(nl.as_bytes());
                } else {
                    let _ = stdout.write_all(&[b]);
                }
                let _ = stdout.flush();
            } else {
                eprint!("[port {p}] {b}{nl}");
            }
        }
        if ticks.is_some_and(|n| t.n + 1 >= n) {
            return Ok(());
        }
        // Piped input: stop once it has all been taken (and a tick more, for
        // a last answer).
        if eof && waiting.is_empty() && queued == 0 && ticks.is_none() {
            after_eof += 1;
            if after_eof > 2 {
                return Ok(());
            }
        }
    }
}

/// `geheimnis fpga info|run|check …`: the Life computer.
fn fpga(argv: &[String]) -> Result<(), String> {
    const USE: &str = "usage: geheimnis fpga info|run|check [<file.net|file.lisp> [args...]] [--entry <fn>] (--port <dev> | --sim)";
    let (entry, rest) = take_entry(argv)?;
    let (mut port, mut sim, mut words) = (None, false, Vec::new());
    let mut it = rest.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => port = Some(it.next().ok_or("--port needs a serial device")?),
            "--sim" => sim = true,
            _ => words.push(a),
        }
    }
    let mut board = match (port, sim) {
        (Some(p), false) => gh_fpga::Fpga::serial(&p)?,
        (None, true) => gh_fpga::Fpga::sim(&gh_fpga::default_sim())?,
        _ => return Err(format!("give the board's --port <dev>, or --sim\n{USE}")),
    };
    let (what, file, args) = match words.as_slice() {
        [w] if w == "info" => {
            let i = board.info();
            println!(
                "Life computer v{}: {} words of grid ({} cells), rows up to {} cells, {} probe entries",
                i.version,
                i.mem_words,
                i.mem_words as u64 * 64,
                i.max_wpr as u32 * 64,
                i.max_entries
            );
            return Ok(());
        }
        [w, file, args @ ..] if w == "run" || w == "check" => (w.as_str(), file, args),
        _ => return Err(USE.into()),
    };
    let n = if file.ends_with(".lisp") { lisp_netlist(file, &entry)? } else { read_netlist(file)? };
    let c = gh_life::compile(&n).map_err(|e| e.to_string())?;
    let k = n.inputs.len();
    let show = |v: &[bool]| v.iter().map(|&b| if b { '1' } else { '0' }).collect::<String>();
    if what == "run" {
        if args.len() != k {
            return Err(format!("{file} takes {k} inputs ({}), not {}", n.inputs.join(" "), args.len()));
        }
        let bits = args
            .iter()
            .map(|a| match a.to_lowercase().as_str() {
                "t" | "1" => Ok(true),
                "nil" | "0" => Ok(false),
                _ => Err(format!("an input is t or nil (or 1 or 0), not {a}")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let start = std::time::Instant::now();
        let out = board.run(&c, &bits)?;
        eprintln!("{} generations in {:.2?}", c.settle + gh_fpga::SAMPLE as u64, start.elapsed());
        let printed: Vec<&str> = out.iter().map(|&b| if b { "T" } else { "NIL" }).collect();
        if printed.len() == 1 {
            println!("{}", printed[0]);
        } else {
            println!("({})", printed.join(" "));
        }
        return Ok(());
    }
    println!("{} -> {}", n.inputs.join(" "), n.outputs.join(" "));
    let mut ok = true;
    for i in 0..1u64 << k {
        let bits: Vec<bool> = (0..k).map(|j| i >> (k - 1 - j) & 1 == 1).collect();
        let (hw, want) = (board.run(&c, &bits)?, n.eval(&bits).map_err(|e| e.to_string())?);
        println!("{} -> {} {}", show(&bits), show(&hw), if hw == want { "ok" } else { "MISMATCH" });
        ok &= hw == want;
    }
    if ok { Ok(()) } else { Err("the Life computer disagrees with the netlist".into()) }
}

/// `geheimnis life-check <file.net|file.lisp> [--entry <fn>]`: compile to Life
/// and compare the simulated truth table with the netlist interpreter (and,
/// for Lisp, with the function run as plain Lisp on T/NIL inputs).
fn life_check(argv: &[String]) -> Result<(), String> {
    let (entry, rest) = take_entry(argv)?;
    let file = rest.first().ok_or("usage: geheimnis life-check <file.net|file.lisp> [--entry <fn>]")?;
    let lisp = if file.ends_with(".lisp") { Some((gh_lisp::Lisp::find()?, read_source(file)?)) } else { None };
    let n = match &lisp {
        Some(_) => lisp_netlist(file, &entry)?,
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
        // Inputs of a &rest list are passed as extra arguments, which is
        // what the circuit does too.
        if let Some((l, src)) = &lisp {
            let args: Vec<String> = bits.iter().map(|&b| if b { "t" } else { "nil" }.to_string()).collect();
            let v = l.run(src, &entry, &args)?;
            match printed_bits(&v) {
                Some(lisp_bits) if lisp_bits == want => {}
                _ => {
                    println!("netlist disagrees with the Lisp run on {bits:?}: {v}");
                    want = printed_bits(&v).unwrap_or(want);
                    ok = false;
                }
            }
        }
        let show = |v: &[bool]| v.iter().map(|&b| if b { '1' } else { '0' }).collect::<String>();
        println!("{} -> {} {}", show(&bits), show(&life), if life == want { "ok" } else { "MISMATCH" });
        ok &= life == want;
    }
    if ok { Ok(()) } else { Err("simulation disagrees with the netlist".into()) }
}

fn build_lisp(args: Args) -> Result<(), String> {
    match args.target.as_str() {
        "netlist" | "life" => {
            let n = lisp_netlist(&args.file, &args.entry)?;
            build_netlist(args, n)
        }
        t => Err(format!("target {t} is not implemented yet for .lisp input (use netlist or life)")),
    }
}

/// `geheimnis run <file.lisp> [args...] [--entry <fn>]`: run a function as plain
/// Common Lisp; arguments are integers, t or nil.
fn run_lisp(argv: &[String]) -> Result<(), String> {
    let (entry, rest) = take_entry(argv)?;
    let file = rest.first().ok_or("usage: geheimnis run <file.lisp> [args...] [--entry <fn>]")?;
    let v = gh_lisp::Lisp::find()?.run(&read_source(file)?, &entry, &rest[1..]).map_err(|e| format!("{file}: {e}"))?;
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
        Some("fpga") => fpga(&argv[1..]),
        Some("machine") => machine(&argv[1..]),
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
        assert_eq!(p.entry, "main");
        assert_eq!(parse_args(&a("build x.lisp --entry any-of")).unwrap().entry, "any-of");
    }

    #[test]
    fn reads_printed_bits() {
        assert_eq!(printed_bits("(T NIL T)"), Some(vec![true, false, true]));
        assert_eq!(printed_bits("NIL"), Some(vec![false]));
        assert_eq!(printed_bits("(1 2)"), None);
    }

    #[test]
    fn rejects_bad_target() {
        assert!(parse_args(&a("build x.gh --target=nes")).is_err());
    }
}
