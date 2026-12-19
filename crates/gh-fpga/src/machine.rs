// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Machines: circuits run tick after tick, with registers and I/O.
//!
//! A machine (`defmachine` in Lisp) is a step function. The Life computer
//! keeps its registers and an input queue, and every tick:
//!
//! 1. sets the circuit's inputs from the *sources*: the registers, and the
//!    byte at the head of the input queue with its port and a valid bit;
//! 2. holds them for `settle` generations and reads the outputs, the
//!    *sinks*, over the next [`crate::SAMPLE`] generations;
//! 3. loads the registers from the sinks, pops the queue if `take` (and it
//!    is not empty), and sends `out` to `out-port` if `out-valid`.
//!
//! Nothing waits for I/O: with an empty queue the machine runs its next tick
//! anyway, and sees `in-valid` false. Sources and sinks are 64-bit words laid
//! out as below; [`Layout`] maps a circuit's signal names onto them. Every
//! backend ([`NetlistCore`], [`LifeCore`], the Verilator model and the board)
//! runs exactly these ticks, so their traces can be compared.

use gh_life::{LifeCircuit, LiveRun};
use gh_netlist::{Annotated, Netlist};
use std::collections::VecDeque;

/// Register bits the Life computer holds (sources and sinks 0..48).
pub const REGISTER_BITS: usize = 48;
/// Source bits: the input byte, its port, whether there is one.
pub const IN: usize = 48;
pub const IN_PORT: usize = 56;
pub const IN_VALID: usize = 60;
/// Sink bits: the output byte, its port, whether to send it, and whether
/// the input byte was taken.
pub const OUT: usize = 48;
pub const OUT_PORT: usize = 56;
pub const OUT_VALID: usize = 60;
pub const TAKE: usize = 61;
/// Bytes the input queue holds.
pub const QUEUE: usize = 16;

/// The port of the terminal (the host's stdin and stdout).
pub const TERMINAL: u8 = 0;

/// Where each of a machine circuit's inputs comes from and each output goes.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Source bit of each circuit input, in order.
    pub sources: Vec<usize>,
    /// Sink bit of each circuit output, in order.
    pub sinks: Vec<usize>,
    /// The registers at power-on.
    pub initial: u64,
    pub registers: Vec<gh_netlist::Register>,
}

impl Layout {
    /// The layout of a `defmachine` netlist (it has `#@ register` lines).
    pub fn new(a: &Annotated) -> Result<Layout, String> {
        let mut named: Vec<(String, usize, usize)> = vec![]; // (input name, source, sink)
        let mut at = 0;
        let mut initial = 0u64;
        for r in &a.registers {
            for i in 0..r.width {
                named.push((format!("{}{i}", r.name), at + i, at + i));
            }
            if r.width < 64 && r.initial >> r.width != 0 {
                return Err(format!("register {} starts at {}, which needs more than {} bits", r.name, r.initial, r.width));
            }
            initial |= r.initial << at;
            at += r.width;
        }
        if at > REGISTER_BITS {
            return Err(format!("{at} register bits; the Life computer holds {REGISTER_BITS}"));
        }
        let source = |name: &str| -> Option<usize> {
            if let Some((_, s, _)) = named.iter().find(|(n, ..)| n == name) {
                return Some(*s);
            }
            let num = |prefix: &str, n: usize| name.strip_prefix(prefix).and_then(|d| d.parse::<usize>().ok()).filter(|&i| i < n);
            match name {
                "in_valid" => Some(IN_VALID),
                _ => num("in_port", 4).map(|i| IN_PORT + i).or_else(|| num("in", 8).map(|i| IN + i)),
            }
        };
        let sink = |name: &str| -> Option<usize> {
            if let Some(reg) = name.strip_prefix("next_") {
                return named.iter().find(|(n, ..)| n == reg).map(|(_, _, s)| *s);
            }
            let num = |prefix: &str, n: usize| name.strip_prefix(prefix).and_then(|d| d.parse::<usize>().ok()).filter(|&i| i < n);
            match name {
                "out_valid" => Some(OUT_VALID),
                "take" => Some(TAKE),
                _ => num("out_port", 4).map(|i| OUT_PORT + i).or_else(|| num("out", 8).map(|i| OUT + i)),
            }
        };
        let n = &a.netlist;
        let sources = n
            .inputs
            .iter()
            .map(|i| source(i).ok_or_else(|| format!("{i} is not a machine input (is this a defmachine?)")))
            .collect::<Result<Vec<_>, _>>()?;
        let sinks = n
            .outputs
            .iter()
            .map(|o| sink(o).ok_or_else(|| format!("{o} is not a machine output (is this a defmachine?)")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Layout { sources, sinks, initial, registers: a.registers.clone() })
    }

    /// The netlist without its constant-0 outputs, and the layout to go
    /// with it: their sinks are 0 anyway, and in Game of Life each would
    /// still take a column of the grid.
    pub fn prune(&self, n: &Netlist) -> Result<(Netlist, Layout), String> {
        let exprs = n.to_exprs().map_err(|e| e.to_string())?;
        let keep: Vec<bool> = exprs.iter().map(|e| **e != gh_netlist::Expr::Const(false)).collect();
        let mut pruned = n.clone();
        pruned.outputs = n.outputs.iter().zip(&keep).filter(|(_, &k)| k).map(|(o, _)| o.clone()).collect();
        let mut layout = self.clone();
        layout.sinks = self.sinks.iter().zip(&keep).filter(|(_, &k)| k).map(|(s, _)| *s).collect();
        Ok((pruned, layout))
    }

    /// The circuit's inputs for a tick with these sources.
    pub fn inputs(&self, sources: u64) -> Vec<bool> {
        self.sources.iter().map(|&b| sources >> b & 1 == 1).collect()
    }

    /// The sinks of a tick whose circuit outputs were `outputs`.
    pub fn sinks(&self, outputs: &[bool]) -> u64 {
        self.sinks.iter().zip(outputs).fold(0, |acc, (&b, &v)| acc | (v as u64) << b)
    }
}

/// What the machine did in a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    /// Ticks since power-on, from 0.
    pub n: u64,
    pub sinks: u64,
}

impl Tick {
    /// The byte sent, with its port, if one was.
    pub fn output(&self) -> Option<(u8, u8)> {
        (self.sinks >> OUT_VALID & 1 == 1).then_some(((self.sinks >> OUT_PORT & 15) as u8, (self.sinks >> OUT & 255) as u8))
    }

    /// The registers after the tick.
    pub fn registers(&self) -> u64 {
        self.sinks & ((1 << REGISTER_BITS) - 1)
    }
}

/// A running machine, whatever runs it.
pub trait Machine {
    /// Queues a byte from `port`; false (and nothing queued) when the queue is full.
    fn send(&mut self, port: u8, byte: u8) -> Result<bool, String>;
    /// Waits for the next tick to finish.
    fn tick(&mut self) -> Result<Tick, String>;
}

/// One tick of a step function in software: sources in, sinks out.
pub trait Core {
    fn step(&mut self, sources: u64) -> Result<u64, String>;
}

/// The step function as a netlist: instant, and the reference.
pub struct NetlistCore {
    netlist: Netlist,
    layout: Layout,
}

impl NetlistCore {
    pub fn new(netlist: Netlist, layout: Layout) -> NetlistCore {
        NetlistCore { netlist, layout }
    }
}

impl Core for NetlistCore {
    fn step(&mut self, sources: u64) -> Result<u64, String> {
        let out = self.netlist.eval(&self.layout.inputs(sources)).map_err(|e| e.to_string())?;
        Ok(self.layout.sinks(&out))
    }
}

/// The step function as Game of Life, simulated in software: what the
/// hardware does, generation by generation.
pub struct LifeCore {
    run: LiveRun,
    settle: u64,
    layout: Layout,
}

impl LifeCore {
    pub fn new(circuit: &LifeCircuit, layout: Layout) -> LifeCore {
        LifeCore { run: LiveRun::new(circuit), settle: circuit.settle, layout }
    }
}

impl Core for LifeCore {
    fn step(&mut self, sources: u64) -> Result<u64, String> {
        let out = self.run.sample(&self.layout.inputs(sources), self.settle, crate::SAMPLE as u64);
        Ok(self.layout.sinks(&out))
    }
}

/// A machine run in software by a [`Core`]: the registers and the queue.
pub struct SoftMachine<C: Core> {
    core: C,
    registers: u64,
    queue: VecDeque<(u8, u8)>,
    n: u64,
}

impl<C: Core> SoftMachine<C> {
    pub fn new(core: C, layout: &Layout) -> SoftMachine<C> {
        SoftMachine { core, registers: layout.initial, queue: VecDeque::new(), n: 0 }
    }
}

/// The sources of a tick: the registers and the head of the queue.
pub fn sources(registers: u64, head: Option<(u8, u8)>) -> u64 {
    match head {
        Some((port, byte)) => registers | (byte as u64) << IN | ((port & 15) as u64) << IN_PORT | 1 << IN_VALID,
        None => registers,
    }
}

impl<C: Core> Machine for SoftMachine<C> {
    fn send(&mut self, port: u8, byte: u8) -> Result<bool, String> {
        if self.queue.len() == QUEUE {
            return Ok(false);
        }
        self.queue.push_back((port & 15, byte));
        Ok(true)
    }

    fn tick(&mut self) -> Result<Tick, String> {
        let sinks = self.core.step(sources(self.registers, self.queue.front().copied()))?;
        self.registers = sinks & ((1 << REGISTER_BITS) - 1);
        if sinks >> TAKE & 1 == 1 {
            self.queue.pop_front();
        }
        let t = Tick { n: self.n, sinks };
        self.n += 1;
        Ok(t)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `defmachine main ((ticks 4)) (if in-valid (tick :take t :out in) (tick :ticks (increment ticks)))`,
    /// as the elaborator writes it.
    pub const ECHO: &str = "#@ register ticks 4 0
input ticks0 ticks1 ticks2 ticks3 in0 in1 in2 in3 in4 in5 in6 in7 in_port0 in_port1 in_port2 in_port3 in_valid
n1 = not ticks0
n2 = xor ticks0 ticks1
n3 = and ticks0 ticks1
n4 = xor ticks2 n3
n5 = and ticks2 n3
n6 = xor ticks3 n5
n8 = not in_valid
next_ticks0 = or (and ticks0 in_valid) (and n1 n8)
next_ticks1 = or (and ticks1 in_valid) (and n2 n8)
next_ticks2 = or (and ticks2 in_valid) (and n4 n8)
next_ticks3 = or (and ticks3 in_valid) (and n6 n8)
out0 = and in0 in_valid
out1 = and in1 in_valid
out2 = and in2 in_valid
out3 = and in3 in_valid
out4 = and in4 in_valid
out5 = and in5 in_valid
out6 = and in6 in_valid
out7 = and in7 in_valid
out_port0 = buf 0
out_port1 = buf 0
out_port2 = buf 0
out_port3 = buf 0
out_valid = buf in_valid
take = buf in_valid
output next_ticks0 next_ticks1 next_ticks2 next_ticks3 out0 out1 out2 out3 out4 out5 out6 out7 out_port0 out_port1 out_port2 out_port3 out_valid take
";

    fn echo() -> (Annotated, Layout) {
        let a = Annotated::parse(ECHO).unwrap();
        let l = Layout::new(&a).unwrap();
        (a, l)
    }

    #[test]
    fn layout_maps_names() {
        let (_, l) = echo();
        assert_eq!(&l.sources[..5], &[0, 1, 2, 3, IN]);
        assert_eq!(*l.sources.last().unwrap(), IN_VALID);
        assert_eq!(&l.sinks[..5], &[0, 1, 2, 3, OUT]);
        assert_eq!(&l.sinks[l.sinks.len() - 2..], &[OUT_VALID, TAKE]);
        let plain = Annotated::parse("input a\noutput a\n").unwrap();
        assert!(Layout::new(&plain).is_err());
    }

    /// The machine counts while nothing waits, and echoes each byte as it
    /// comes, without stopping: polling, not blocking.
    #[test]
    fn echo_polls_and_echoes() {
        let (a, l) = echo();
        let mut m = SoftMachine::new(NetlistCore::new(a.netlist, l.clone()), &l);
        let mut out = vec![];
        let mut counts = vec![];
        for n in 0..12 {
            if n == 3 {
                assert!(m.send(TERMINAL, b'h').unwrap());
                assert!(m.send(TERMINAL, b'i').unwrap());
            }
            let t = m.tick().unwrap();
            assert_eq!(t.n, n);
            out.extend(t.output().map(|(_, b)| b));
            counts.push(t.registers());
        }
        assert_eq!(out, b"hi");
        // Ticks 0-2 count, 3 and 4 echo (the count holds), then it counts on.
        assert_eq!(counts, [1, 2, 3, 3, 3, 4, 5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn pruning_drops_constant_zero_outputs() {
        let (a, l) = echo();
        let (n, p) = l.prune(&a.netlist).unwrap();
        assert_eq!(n.outputs.len(), a.netlist.outputs.len() - 4);
        assert!(!n.outputs.iter().any(|o| o.starts_with("out_port")));
        assert_eq!(p.sinks.len(), n.outputs.len());
        // Same ticks either way.
        let mut full = SoftMachine::new(NetlistCore::new(a.netlist.clone(), l.clone()), &l);
        let mut pruned = SoftMachine::new(NetlistCore::new(n, p.clone()), &p);
        full.send(TERMINAL, b'x').unwrap();
        pruned.send(TERMINAL, b'x').unwrap();
        for _ in 0..3 {
            assert_eq!(full.tick().unwrap(), pruned.tick().unwrap());
        }
    }

    #[test]
    fn queue_is_bounded() {
        let (a, l) = echo();
        let mut m = SoftMachine::new(NetlistCore::new(a.netlist, l.clone()), &l);
        for i in 0..QUEUE {
            assert!(m.send(TERMINAL, i as u8).unwrap());
        }
        assert!(!m.send(TERMINAL, 99).unwrap());
    }

    /// The same machine in Game of Life (software) ticks exactly like the netlist.
    #[test]
    fn life_core_matches_the_netlist() {
        let (a, l) = echo();
        let c = gh_life::compile(&a.netlist).unwrap();
        let mut life = SoftMachine::new(LifeCore::new(&c, l.clone()), &l);
        let mut reference = SoftMachine::new(NetlistCore::new(a.netlist.clone(), l.clone()), &l);
        for m in [&mut life as &mut dyn Machine, &mut reference] {
            m.send(TERMINAL, b'A').unwrap();
        }
        for _ in 0..4 {
            assert_eq!(life.tick().unwrap(), reference.tick().unwrap());
        }
    }

    /// Every `;; expect-io: <typed> => <printed>` line of `examples/lisp`
    /// holds: with the typed bytes queued before tick 0, the machine prints
    /// exactly that (checked on the netlist, with every installed Lisp).
    #[test]
    fn examples_meet_their_io_expectations() {
        let Ok(lisp) = gh_lisp::Lisp::find() else {
            eprintln!("no Common Lisp installed: skipping");
            return;
        };
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lisp");
        let mut checked = 0;
        for f in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            let src = std::fs::read_to_string(&f).unwrap();
            for line in src.lines() {
                let Some((typed, printed)) = line.strip_prefix(";; expect-io:").and_then(|r| r.split_once("=>")) else {
                    continue;
                };
                let (typed, printed) = (typed.trim().as_bytes(), printed.trim().as_bytes());
                let a = lisp.netlist(&src, "main").unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                let l = Layout::new(&a).unwrap();
                let mut m = SoftMachine::new(NetlistCore::new(a.netlist, l.clone()), &l);
                for &b in typed {
                    assert!(m.send(TERMINAL, b).unwrap());
                }
                let mut out = vec![];
                for _ in 0..200 {
                    if out.len() == printed.len() {
                        break;
                    }
                    out.extend(m.tick().unwrap().output().map(|(_, b)| b));
                }
                assert_eq!(String::from_utf8_lossy(&out), String::from_utf8_lossy(printed), "{}: {line}", f.display());
                checked += 1;
            }
        }
        assert!(checked >= 2);
    }
}
