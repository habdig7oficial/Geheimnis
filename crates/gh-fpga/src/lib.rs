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

//! The host side of the Life computer: a Game of Life engine in an FPGA
//! (`hw/rtl`) that runs the patterns `gh-life` compiles, so the gliders do
//! the computing.
//!
//! [`Fpga`] speaks the byte protocol documented in `hw/rtl/life_core.v`, to
//! the board over a serial port ([`Fpga::serial`]) or to its Verilator model
//! (`hw/build.sh sim`) over a pipe ([`Fpga::sim`]): the same bytes either way.
//! [`Fpga::run`] runs a combinational circuit once, as [`LifeCircuit::run`]
//! does in software; [`Fpga::start`] runs a machine (see [`machine`]) tick
//! after tick, with live I/O.

pub mod machine;

use gh_life::circuit::Probe;
use gh_life::{Grid, Injection, LifeCircuit};
use machine::{Layout, Machine, Tick};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

/// The board's serial speed: 50 MHz / 25, and exact on the ULX3S's FTDI chip.
pub const BAUD: u32 = 2_000_000;

/// Generations sampled after a circuit settles, as in [`LifeCircuit::run`].
pub const SAMPLE: u32 = 60;

/// The protocol this host speaks.
pub const VERSION: u8 = 2;

/// What the hardware reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub version: u8,
    /// Grid memory, in 64-cell words.
    pub mem_words: u32,
    /// Widest row, in words.
    pub max_wpr: u16,
    pub max_entries: usize,
}

/// What an entry does after every generation (see `hw/rtl/life_core.v`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// OR the mask into the word when the generation is `phase` mod 30 and
    /// source bit `index` is 1.
    Inject { phase: u8 },
    /// While sampling, set sink bit `index` if the word has a live cell under the mask.
    Probe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Word address: row * words per row + word.
    pub addr: u32,
    pub kind: Kind,
    pub index: u8,
    pub mask: u64,
}

/// Word masks of `cells` (pattern coordinates) on `grid`, by address; cells
/// outside the grid are dropped.
fn masks(grid: &Grid, cells: impl IntoIterator<Item = (i64, i64)>) -> Vec<(u32, u64)> {
    let wpr = grid.width.div_ceil(64) as i64;
    let mut m: std::collections::BTreeMap<u32, u64> = Default::default();
    for (x, y) in cells {
        let (gx, gy) = (x - grid.x0, y - grid.y0);
        if gx < 0 || gy < 0 || gx >= grid.width as i64 || gy >= grid.height as i64 {
            continue;
        }
        *m.entry((gy * wpr + gx / 64) as u32).or_default() |= 1 << (gx % 64);
    }
    m.into_iter().collect()
}

/// Probe entries reading `probes` on `grid` into sink bits `sink(i)`.
pub fn probe_entries(grid: &Grid, probes: &[Probe], sink: impl Fn(usize) -> usize) -> Vec<Entry> {
    let mut out = vec![];
    for (i, p) in probes.iter().enumerate() {
        let cells = (p.rect.y0..=p.rect.y1).flat_map(|y| (p.rect.x0..=p.rect.x1).map(move |x| (x, y)));
        for (addr, mask) in masks(grid, cells) {
            out.push(Entry { addr, kind: Kind::Probe, index: sink(i) as u8, mask });
        }
    }
    out
}

/// Inject entries feeding the circuit's inputs from source bits `source(input)`.
pub fn inject_entries(grid: &Grid, injections: &[Injection], source: impl Fn(usize) -> usize) -> Vec<Entry> {
    let mut out = vec![];
    for inj in injections {
        for (addr, mask) in masks(grid, inj.cells.0.iter().copied()) {
            out.push(Entry { addr, kind: Kind::Inject { phase: inj.phase as u8 }, index: source(inj.input) as u8, mask });
        }
    }
    out
}

/// A message from the Life computer.
enum Message {
    Reply(u8, Vec<u8>),
    Tick(Tick),
}

/// A connection to the Life computer.
pub struct Fpga {
    tx: Box<dyn Write + Send>,
    replies: Receiver<(u8, Vec<u8>)>,
    ticks: Receiver<Tick>,
    child: Option<Child>,
    info: Info,
}

impl Drop for Fpga {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            // Closing its stdin ends the simulator.
            self.tx = Box::new(std::io::sink());
            let _ = c.wait();
        }
    }
}

/// Where `hw/build.sh sim` puts the simulator, unless `GEHEIMNIS_FPGA_SIM`
/// names another.
pub fn default_sim() -> PathBuf {
    match std::env::var_os("GEHEIMNIS_FPGA_SIM") {
        Some(p) => p.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/hw/sim/life-sim"),
    }
}

type R<T> = Result<T, String>;

/// Reads messages until the link closes.
fn read_messages(mut rx: Box<dyn Read + Send>, mut deliver: impl FnMut(Message) -> bool) {
    let mut read = |buf: &mut [u8]| -> bool {
        let mut at = 0;
        while at < buf.len() {
            match rx.read(&mut buf[at..]) {
                Ok(0) => return false,
                Ok(n) => at += n,
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    };
    loop {
        let mut tag = [0u8];
        if !read(&mut tag) {
            return;
        }
        let len = match tag[0] {
            b'i' | b'q' | b'x' => 8,
            b't' => 12,
            _ => 0,
        };
        let mut body = vec![0; len];
        if !read(&mut body) {
            return;
        }
        let m = if tag[0] == b't' {
            Message::Tick(Tick {
                n: u32::from_le_bytes(body[..4].try_into().unwrap()) as u64,
                sinks: u64::from_le_bytes(body[4..].try_into().unwrap()),
            })
        } else {
            Message::Reply(tag[0], body)
        };
        if !deliver(m) {
            return;
        }
    }
}

impl Fpga {
    /// The Verilator model, started from `path` (see [`default_sim`]).
    pub fn sim(path: &Path) -> R<Fpga> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the simulator {} ({e}); build it with hw/build.sh sim", path.display()))?;
        let tx = Box::new(child.stdin.take().unwrap());
        let rx = Box::new(child.stdout.take().unwrap());
        Fpga::connect(tx, rx, Some(child))
    }

    /// The board, on serial port `port` (e.g. /dev/cu.usbserial-… or /dev/ttyUSB0).
    pub fn serial(port: &str) -> R<Fpga> {
        let p = serialport::new(port, BAUD)
            .timeout(Duration::from_secs(1))
            .open()
            .map_err(|e| format!("cannot open {port}: {e}"))?;
        let rx = p.try_clone().map_err(|e| format!("{port}: {e}"))?;
        Fpga::connect(Box::new(p), Box::new(rx), None)
    }

    fn connect(tx: Box<dyn Write + Send>, rx: Box<dyn Read + Send>, child: Option<Child>) -> R<Fpga> {
        let (reply_tx, replies) = channel();
        let (tick_tx, ticks) = channel();
        std::thread::spawn(move || {
            read_messages(rx, |m| match m {
                Message::Reply(tag, body) => reply_tx.send((tag, body)).is_ok(),
                Message::Tick(t) => {
                    let _ = tick_tx.send(t);
                    true
                }
            })
        });
        let mut f = Fpga { tx, replies, ticks, child, info: Info { version: 0, mem_words: 0, max_wpr: 0, max_entries: 0 } };
        f.send(b"I")?;
        let b = f.reply(b'i')?;
        f.info = Info {
            version: b[0],
            mem_words: u32::from_le_bytes(b[1..5].try_into().unwrap()),
            max_wpr: u16::from_le_bytes(b[5..7].try_into().unwrap()),
            max_entries: b[7] as usize * 64,
        };
        if f.info.version != VERSION {
            return Err(format!(
                "the Life computer speaks protocol {}, this program {VERSION}: rebuild it (hw/build.sh)",
                f.info.version
            ));
        }
        Ok(f)
    }

    pub fn info(&self) -> Info {
        self.info
    }

    fn send(&mut self, bytes: &[u8]) -> R<()> {
        self.tx.write_all(bytes).and_then(|_| self.tx.flush()).map_err(|e| format!("sending to the Life computer: {e}"))
    }

    /// The next reply, which must be `tag`.
    fn reply(&mut self, tag: u8) -> R<Vec<u8>> {
        match self.replies.recv() {
            Ok((t, body)) if t == tag => Ok(body),
            Ok((t, _)) => Err(format!("the Life computer answered {:?}, not {:?}", t as char, tag as char)),
            Err(_) => Err("the Life computer stopped answering".into()),
        }
    }

    fn ok(&mut self) -> R<()> {
        self.reply(b'k').map(|_| ())
    }

    /// Sets the grid's size in cells (and the generation count to 0).
    pub fn grid(&mut self, width: usize, height: usize) -> R<()> {
        let fits = width.div_ceil(64) <= self.info.max_wpr as usize
            && width.div_ceil(64) * height <= self.info.mem_words as usize
            && width <= u16::MAX as usize
            && height <= u16::MAX as usize;
        if width == 0 || height == 0 || !fits {
            return Err(format!(
                "a {width}x{height} grid does not fit the Life computer ({} words, rows up to {} cells)",
                self.info.mem_words,
                self.info.max_wpr as usize * 64
            ));
        }
        let mut c = vec![b'G'];
        c.extend((width as u16).to_le_bytes());
        c.extend((height as u16).to_le_bytes());
        self.send(&c)?;
        self.ok()
    }

    /// Kills every cell.
    pub fn clear(&mut self) -> R<()> {
        self.send(b"Z")?;
        self.ok()
    }

    /// Writes words from address `addr` (row-major, `wpr` words a row).
    pub fn write(&mut self, addr: u32, words: &[u64]) -> R<()> {
        for (i, chunk) in words.chunks(u16::MAX as usize).enumerate() {
            let mut c = vec![b'B'];
            c.extend((addr + (i * u16::MAX as usize) as u32).to_le_bytes());
            c.extend((chunk.len() as u16).to_le_bytes());
            for w in chunk {
                c.extend(w.to_le_bytes());
            }
            self.send(&c)?;
            self.ok()?;
        }
        Ok(())
    }

    /// Loads `grid`: its size and live cells (sending only non-empty words).
    pub fn load(&mut self, grid: &Grid) -> R<()> {
        self.grid(grid.width, grid.height)?;
        self.clear()?;
        let (words, _) = grid.words();
        let mut i = 0;
        while i < words.len() {
            if words[i] == 0 {
                i += 1;
                continue;
            }
            let start = i;
            while i < words.len() && words[i] != 0 {
                i += 1;
            }
            self.write(start as u32, &words[start..i])?;
        }
        Ok(())
    }

    /// Replaces the entry list, run in this order after every generation.
    pub fn entries(&mut self, entries: &[Entry]) -> R<()> {
        if entries.len() > self.info.max_entries || entries.iter().any(|e| e.index >= 64) {
            return Err(format!(
                "the circuit needs {} entries (inputs and probes); the Life computer has {}",
                entries.len(),
                self.info.max_entries
            ));
        }
        let mut c = vec![b'J'];
        c.extend((entries.len() as u16).to_le_bytes());
        for e in entries {
            c.extend(e.addr.to_le_bytes());
            match e.kind {
                Kind::Inject { phase } => c.extend([0, phase]),
                Kind::Probe => c.extend([1, 0]),
            }
            c.push(e.index);
            c.extend(e.mask.to_le_bytes());
        }
        self.send(&c)?;
        self.ok()
    }

    /// Sets the source bits that inject entries read.
    pub fn sources(&mut self, bits: u64) -> R<()> {
        let mut c = vec![b'V'];
        c.extend(bits.to_le_bytes());
        self.send(&c)?;
        self.ok()
    }

    /// Clears the sink bits.
    pub fn clear_sinks(&mut self) -> R<()> {
        self.send(b"C")?;
        self.ok()
    }

    /// Steps `gens` generations; if `sample`, the probes watch every one.
    pub fn step(&mut self, gens: u32, sample: bool) -> R<()> {
        let mut c = vec![b'R'];
        c.extend(gens.to_le_bytes());
        c.push(sample as u8);
        self.send(&c)?;
        self.ok()
    }

    /// The sink bits: bit i is what probe entries with index i saw.
    pub fn sinks(&mut self) -> R<u64> {
        self.send(b"Q")?;
        Ok(u64::from_le_bytes(self.reply(b'q')?.try_into().unwrap()))
    }

    /// The word at `addr`.
    pub fn peek(&mut self, addr: u32) -> R<u64> {
        let mut c = vec![b'X'];
        c.extend(addr.to_le_bytes());
        self.send(&c)?;
        Ok(u64::from_le_bytes(self.reply(b'x')?.try_into().unwrap()))
    }

    /// All `n` words from address 0.
    pub fn words(&mut self, n: usize) -> R<Vec<u64>> {
        (0..n as u32).map(|a| self.peek(a)).collect()
    }

    /// Runs `circuit` on `inputs` and reads its outputs: what
    /// [`LifeCircuit::run`] computes, with the gliders flying in hardware.
    pub fn run(&mut self, circuit: &LifeCircuit, inputs: &[bool]) -> R<Vec<bool>> {
        let n = circuit.probes.len();
        if n > 64 {
            return Err(format!("the circuit has {n} outputs; the Life computer reads at most 64"));
        }
        let grid = circuit.grid(inputs);
        let settle = u32::try_from(circuit.settle).map_err(|_| "the circuit settles too late".to_string())?;
        self.load(&grid)?;
        self.entries(&probe_entries(&grid, &circuit.probes, |i| i))?;
        self.clear_sinks()?;
        self.step(settle, false)?;
        self.step(SAMPLE, true)?;
        let bits = self.sinks()?;
        Ok((0..n).map(|i| bits >> i & 1 == 1).collect())
    }

    /// Queues a byte for a machine (before or while it runs); false when the
    /// queue is full.
    pub fn send_byte(&mut self, port: u8, byte: u8) -> R<bool> {
        self.send(&[b'T', port & 15, byte])?;
        match self.replies.recv() {
            Ok((b'k', _)) => Ok(true),
            Ok((b'f', _)) => Ok(false),
            Ok((t, _)) => Err(format!("the Life computer answered {:?} to a byte", t as char)),
            Err(_) => Err("the Life computer stopped answering".into()),
        }
    }

    /// Loads `image` and starts it: from now on a tick event comes after every tick.
    pub fn start(&mut self, image: &MachineImage) -> R<()> {
        self.load(&image.grid)?;
        self.entries(&image.entries)?;
        let settle = u32::try_from(image.settle).map_err(|_| "the circuit settles too late".to_string())?;
        let mut c = vec![b'M'];
        c.extend(settle.to_le_bytes());
        c.push(SAMPLE as u8);
        c.extend(image.layout.initial.to_le_bytes());
        self.send(&c)?;
        self.ok()
    }

    /// Stops a machine at the end of its tick.
    pub fn stop(&mut self) -> R<()> {
        self.send(b"S")?;
        self.ok()
    }

    /// The next tick of the running machine.
    pub fn next_tick(&mut self) -> R<Tick> {
        self.ticks.recv().map_err(|_| "the Life computer stopped answering".into())
    }
}

/// A machine compiled for the Life computer: its live pattern (inputs
/// removed), and entries that feed the inputs from the sources and read the
/// outputs into the sinks.
pub struct MachineImage {
    pub grid: Grid,
    pub entries: Vec<Entry>,
    pub settle: u64,
    pub layout: Layout,
}

impl MachineImage {
    pub fn new(circuit: &LifeCircuit, layout: Layout) -> MachineImage {
        let grid = circuit.live_grid();
        // Injections first: a probe after them sees their gliders, as in
        // gh_life::LiveRun.
        let mut entries = inject_entries(&grid, &circuit.injections(), |i| layout.sources[i]);
        entries.extend(probe_entries(&grid, &circuit.probes, |i| layout.sinks[i]));
        MachineImage { grid, entries, settle: circuit.settle, layout }
    }
}

/// A machine running on the Life computer.
pub struct FpgaMachine {
    pub fpga: Fpga,
}

impl FpgaMachine {
    /// Loads and starts `image`, with `queued` bytes (port, byte) already
    /// waiting at tick 0.
    pub fn start(mut fpga: Fpga, image: &MachineImage, queued: &[(u8, u8)]) -> R<FpgaMachine> {
        for &(port, byte) in queued {
            if !fpga.send_byte(port, byte)? {
                return Err("more bytes than the input queue holds".into());
            }
        }
        fpga.start(image)?;
        Ok(FpgaMachine { fpga })
    }
}

impl Machine for FpgaMachine {
    fn send(&mut self, port: u8, byte: u8) -> R<bool> {
        self.fpga.send_byte(port, byte)
    }

    fn tick(&mut self) -> R<Tick> {
        self.fpga.next_tick()
    }
}

#[cfg(test)]
mod tests {
    use super::machine::*;
    use super::*;

    /// The simulator, or None (with a note) when it has not been built.
    fn sim() -> Option<Fpga> {
        let path = default_sim();
        if !path.exists() {
            eprintln!("{} not built (hw/build.sh sim): skipping", path.display());
            return None;
        }
        Some(Fpga::sim(&path).unwrap())
    }

    fn random_grid(width: usize, height: usize, seed: &mut u64) -> Grid {
        let mut g = Grid::new(0, 0, width, height);
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 7;
                *seed ^= *seed << 17;
                g.set(x, y, *seed % 100 < 35);
            }
        }
        g
    }

    #[test]
    fn probe_entries_cover_probes_exactly() {
        let g = Grid::new(-10, -5, 200, 50);
        let rect = gh_life::synth::Rect { x0: 50, y0: -7, x1: 60, y1: -4 };
        let e = probe_entries(&g, &[Probe { name: "a".into(), rect }], |_| 7);
        // x 60..=70 in the grid: bits 60..63 of word 0, 0..6 of word 1; rows 0 and 1.
        let wpr = 4;
        assert_eq!(e.len(), 4);
        assert_eq!((e[0].addr, e[0].mask, e[0].index, e[0].kind), (0, 0xF << 60, 7, Kind::Probe));
        assert_eq!((e[1].addr, e[1].mask), (1, 0x7F));
        assert_eq!((e[2].addr, e[3].addr), (wpr, wpr + 1));
    }

    /// The hardware steps every grid exactly like the golden model,
    /// Grid::step, including the borders and partial last words.
    #[test]
    fn engine_matches_the_golden_model() {
        let Some(mut f) = sim() else { return };
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for (width, height, gens) in
            [(1, 1, 3), (5, 4, 9), (63, 17, 20), (64, 3, 7), (65, 9, 33), (130, 31, 50), (200, 12, 101), (8, 8, 1)]
        {
            let mut g = random_grid(width, height, &mut seed);
            f.load(&g).unwrap();
            let mut done = 0;
            for chunk in [1, gens / 2, gens - gens / 2 - 1].into_iter().filter(|&c| c > 0) {
                f.step(chunk, false).unwrap();
                g.run(chunk as u64);
                done += chunk;
                let (want, _) = g.words();
                assert_eq!(f.words(want.len()).unwrap(), want, "{width}x{height} after {done} generations");
            }
        }
    }

    /// Commands that do not fit are refused, and the computer still answers.
    #[test]
    fn refuses_what_does_not_fit() {
        let Some(mut f) = sim() else { return };
        let info = f.info();
        assert_eq!(info.version, VERSION);
        assert!(f.grid(info.max_wpr as usize * 64 + 1, 1).is_err());
        f.send(b"G\x00\x40\x00\x40").unwrap(); // 16384 x 16384: too big
        assert!(f.ok().is_err());
        f.send(b"?").unwrap();
        assert!(f.ok().is_err());
        f.grid(64, 2).unwrap();
        f.clear().unwrap();
        assert_eq!(f.words(2).unwrap(), vec![0, 0]);
    }

    /// Whole circuits: the hardware reads the same outputs as the software
    /// simulation, and both match the netlist. Every input row gets its own
    /// simulator, so the rows run in parallel.
    #[test]
    fn circuits_compute_in_hardware() {
        if sim().is_none() {
            return;
        }
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
        for name in ["mux.net", "full-adder.net"] {
            let src = std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
            let k = gh_netlist::Netlist::parse(&src).unwrap().inputs.len();
            std::thread::scope(|s| {
                for i in 0..1u64 << k {
                    let src = &src;
                    s.spawn(move || {
                        // Circuits hold Rc: one per thread.
                        let n = gh_netlist::Netlist::parse(src).unwrap();
                        let c = gh_life::compile(&n).unwrap();
                        let bits: Vec<bool> = (0..k).map(|j| i >> j & 1 == 1).collect();
                        let hw = sim().unwrap().run(&c, &bits).unwrap();
                        assert_eq!(hw, c.run(&bits), "{name} {bits:?}: hardware vs software Life");
                        assert_eq!(hw, n.eval(&bits).unwrap(), "{name} {bits:?}: hardware vs netlist");
                    });
                }
            });
        }
    }

    /// Inputs fed live by inject entries: the hardware grid stays identical,
    /// word for word, to gh_life::LiveRun while the inputs change.
    #[test]
    fn injection_matches_the_software_model() {
        let Some(mut f) = sim() else { return };
        let n = gh_netlist::Netlist::parse("input a b\no = and a (not b)\noutput o\n").unwrap();
        let c = gh_life::compile(&n).unwrap();
        let mut live = gh_life::LiveRun::new(&c);
        f.load(&live.grid).unwrap();
        f.entries(&inject_entries(&live.grid, &live.injections, |i| i)).unwrap();
        for (inputs, gens) in [([true, false], 45), ([false, true], 31), ([true, true], 64)] {
            f.sources(inputs.iter().enumerate().fold(0, |acc, (i, &b)| acc | (b as u64) << i)).unwrap();
            f.step(gens, false).unwrap();
            for _ in 0..gens {
                live.step(&inputs);
            }
            let (want, _) = live.grid.words();
            assert_eq!(f.words(want.len()).unwrap(), want, "after {inputs:?}");
        }
    }

    /// A machine on the Life computer ticks exactly like the netlist: same
    /// registers, same output, same queue, tick by tick.
    #[test]
    fn machine_ticks_like_the_netlist() {
        let Some(f) = sim() else { return };
        // A small machine, so the test stays quick: a register that toggles
        // every tick, and bit 0 of every byte echoed.
        let a = gh_netlist::Annotated::parse(
            "#@ register t 1 1\ninput t0 in0 in_valid\nnext_t0 = not t0\nout0 = and in0 in_valid\n\
             out_valid = buf in_valid\ntake = buf in_valid\noutput next_t0 out0 out_valid take\n",
        )
        .unwrap();
        let layout = Layout::new(&a).unwrap();
        let c = gh_life::compile(&a.netlist).unwrap();
        let queued = [(TERMINAL, b'o'), (TERMINAL, b'k')];
        let mut hw = FpgaMachine::start(f, &MachineImage::new(&c, layout.clone()), &queued).unwrap();
        let mut reference = SoftMachine::new(NetlistCore::new(a.netlist.clone(), layout.clone()), &layout);
        for &(p, b) in &queued {
            reference.send(p, b).unwrap();
        }
        let mut out = vec![];
        let mut regs = vec![];
        for _ in 0..3 {
            let t = hw.tick().unwrap();
            assert_eq!(t, reference.tick().unwrap());
            out.extend(t.output().map(|(_, b)| b));
            regs.push(t.registers());
        }
        // 'o' and 'k' are odd and odd: bit 0 of each, one per tick, then nothing.
        assert_eq!(out, [1, 1]);
        assert_eq!(regs, [0, 1, 0]);
        hw.fpga.stop().unwrap();
    }
}
