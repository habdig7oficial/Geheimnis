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
//! [`Fpga::run`] runs a compiled circuit the way [`LifeCircuit::run`] does in
//! software, and must give the same answer.

use gh_life::circuit::Probe;
use gh_life::{Grid, LifeCircuit};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The board's serial speed: 50 MHz / 25, and exact on the ULX3S's FTDI chip.
pub const BAUD: u32 = 2_000_000;

/// Generations sampled after a circuit settles, as in [`LifeCircuit::run`].
pub const SAMPLE: u32 = 60;

/// What the hardware reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub version: u8,
    /// Grid memory, in 64-cell words.
    pub mem_words: u32,
    /// Widest row, in words.
    pub max_wpr: u16,
    pub max_entries: u8,
}

/// One probe entry: output `output` reads 1 when a live cell appears under
/// `mask` in word `word` of a row in `row0..=row1` (grid coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub row0: u16,
    pub row1: u16,
    pub word: u16,
    pub output: u8,
    pub mask: u64,
}

/// The probe entries for `probes` on `grid`: one per probe and word it
/// covers, clipped to the grid (cells outside it are dead).
pub fn entries(grid: &Grid, probes: &[Probe]) -> Vec<Entry> {
    let mut out = Vec::new();
    for (i, p) in probes.iter().enumerate() {
        let x0 = (p.rect.x0 - grid.x0).max(0);
        let x1 = (p.rect.x1 - grid.x0).min(grid.width as i64 - 1);
        let y0 = (p.rect.y0 - grid.y0).max(0);
        let y1 = (p.rect.y1 - grid.y0).min(grid.height as i64 - 1);
        if x0 > x1 || y0 > y1 {
            continue;
        }
        for word in x0 / 64..=x1 / 64 {
            let lo = (x0 - word * 64).max(0);
            let hi = (x1 - word * 64).min(63);
            let mask = (!0u64 >> (63 - hi)) & (!0u64 << lo);
            out.push(Entry { row0: y0 as u16, row1: y1 as u16, word: word as u16, output: i as u8, mask });
        }
    }
    out
}

/// A connection to the Life computer.
pub struct Fpga {
    tx: Box<dyn Write>,
    rx: Box<dyn Read>,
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
            .timeout(Duration::from_secs(120))
            .open()
            .map_err(|e| format!("cannot open {port}: {e}"))?;
        let rx = p.try_clone().map_err(|e| format!("{port}: {e}"))?;
        Fpga::connect(Box::new(p), Box::new(rx), None)
    }

    fn connect(tx: Box<dyn Write>, rx: Box<dyn Read>, child: Option<Child>) -> R<Fpga> {
        let mut f = Fpga { tx, rx, child, info: Info { version: 0, mem_words: 0, max_wpr: 0, max_entries: 0 } };
        f.send(b"I")?;
        let b = f.reply(b'i', 8)?;
        f.info = Info {
            version: b[0],
            mem_words: u32::from_le_bytes(b[1..5].try_into().unwrap()),
            max_wpr: u16::from_le_bytes(b[5..7].try_into().unwrap()),
            max_entries: b[7],
        };
        if f.info.version != 1 {
            return Err(format!("unknown Life computer version {}", f.info.version));
        }
        Ok(f)
    }

    pub fn info(&self) -> Info {
        self.info
    }

    fn send(&mut self, bytes: &[u8]) -> R<()> {
        self.tx.write_all(bytes).and_then(|_| self.tx.flush()).map_err(|e| format!("sending to the Life computer: {e}"))
    }

    /// Reads the answer `tag` and `n` bytes after it.
    fn reply(&mut self, tag: u8, n: usize) -> R<Vec<u8>> {
        let mut b = vec![0; n + 1];
        self.rx.read_exact(&mut b[..1]).map_err(|e| format!("no answer from the Life computer: {e}"))?;
        if b[0] != tag {
            return Err(format!("the Life computer answered {:?}, not {:?}", b[0] as char, tag as char));
        }
        self.rx.read_exact(&mut b[1..]).map_err(|e| format!("reading from the Life computer: {e}"))?;
        Ok(b.split_off(1))
    }

    fn ok(&mut self) -> R<()> {
        self.reply(b'k', 0).map(|_| ())
    }

    /// Sets the grid's size in cells.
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

    /// Replaces the probe entries (and keeps the probe bits).
    pub fn probes(&mut self, entries: &[Entry]) -> R<()> {
        if entries.len() > self.info.max_entries as usize || entries.iter().any(|e| e.output >= 64) {
            return Err(format!(
                "the circuit needs {} probe entries; the Life computer has {} (and 64 outputs)",
                entries.len(),
                self.info.max_entries
            ));
        }
        let mut c = vec![b'P', entries.len() as u8];
        for e in entries {
            c.extend(e.row0.to_le_bytes());
            c.extend(e.row1.to_le_bytes());
            c.extend(e.word.to_le_bytes());
            c.push(e.output);
            c.extend(e.mask.to_le_bytes());
        }
        self.send(&c)?;
        self.ok()
    }

    /// Clears the probe bits.
    pub fn clear_probes(&mut self) -> R<()> {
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

    /// The probe bits: bit i is output i.
    pub fn probe_bits(&mut self) -> R<u64> {
        self.send(b"Q")?;
        Ok(u64::from_le_bytes(self.reply(b'q', 8)?.try_into().unwrap()))
    }

    /// The word at `addr`.
    pub fn peek(&mut self, addr: u32) -> R<u64> {
        let mut c = vec![b'X'];
        c.extend(addr.to_le_bytes());
        self.send(&c)?;
        Ok(u64::from_le_bytes(self.reply(b'x', 8)?.try_into().unwrap()))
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
        self.probes(&entries(&grid, &circuit.probes))?;
        self.clear_probes()?;
        self.step(settle, false)?;
        self.step(SAMPLE, true)?;
        let bits = self.probe_bits()?;
        Ok((0..n).map(|i| bits >> i & 1 == 1).collect())
    }
}

#[cfg(test)]
mod tests {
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
    fn entries_cover_probes_exactly() {
        let g = Grid::new(-10, -5, 200, 50);
        let rect = gh_life::synth::Rect { x0: 50, y0: -7, x1: 60, y1: 2 };
        let e = entries(&g, &[Probe { name: "a".into(), rect }]);
        // x 60..=70 in the grid: bits 60..63 of word 0, 0..6 of word 1.
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].row0, e[0].row1, e[0].word, e[0].mask), (0, 7, 0, 0xF << 60));
        assert_eq!((e[1].word, e[1].mask), (1, 0x7F));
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
        assert_eq!(info.version, 1);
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
}
