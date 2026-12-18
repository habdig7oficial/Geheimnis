//! Bit-packed Rule 110 simulator on a finite row.
//!
//! Cell `i` lives in word `i / 64`, bit `i % 64`. Cells outside the row are 0,
//! so wrong values creep in from both edges at most one cell per generation;
//! [`crate::pattern::Universe`] pads the row so the region you look at stays exact.

#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    words: Vec<u64>,
    len: usize,
}

impl Row {
    pub fn zeros(len: usize) -> Self {
        Self { words: vec![0; len.div_ceil(64)], len }
    }

    pub fn from_bits(bits: &[bool]) -> Self {
        let mut r = Self::zeros(bits.len());
        for (i, &b) in bits.iter().enumerate() {
            if b {
                r.words[i / 64] |= 1 << (i % 64);
            }
        }
        r
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> bool {
        self.words[i / 64] >> (i % 64) & 1 == 1
    }

    pub fn bits(&self, range: std::ops::Range<usize>) -> Vec<bool> {
        range.map(|i| self.get(i)).collect()
    }

    pub fn to_bits(&self) -> Vec<bool> {
        self.bits(0..self.len)
    }

    /// Advance one generation into `out` (resized as needed).
    ///
    /// Rule 110 (01101110): `next = (c XOR r) OR (c AND NOT l)`.
    pub fn step_into(&self, out: &mut Row) {
        let n = self.words.len();
        out.len = self.len;
        out.words.resize(n, 0);
        let w = &self.words;
        for k in 0..n {
            let c = w[k];
            let prev = if k > 0 { w[k - 1] } else { 0 };
            let next = if k + 1 < n { w[k + 1] } else { 0 };
            let l = (c << 1) | (prev >> 63);
            let r = (c >> 1) | (next << 63);
            out.words[k] = (c ^ r) | (c & !l);
        }
        let tail = self.len % 64;
        if tail != 0 {
            out.words[n - 1] &= (1u64 << tail) - 1;
        }
    }

    pub fn step(&self) -> Row {
        let mut out = Row::zeros(0);
        self.step_into(&mut out);
        out
    }
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s: String = (0..self.len).map(|i| if self.get(i) { '1' } else { '0' }).collect();
        write!(f, "Row({s})")
    }
}

pub fn bits_from_str(s: &str) -> Vec<bool> {
    s.bytes().filter(|b| *b == b'0' || *b == b'1').map(|b| b == b'1').collect()
}

pub fn bits_to_str(bits: &[bool]) -> String {
    bits.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straightforward per-cell reference implementation.
    fn naive_step(b: &[bool]) -> Vec<bool> {
        (0..b.len())
            .map(|i| {
                let l = i > 0 && b[i - 1];
                let c = b[i];
                let r = i + 1 < b.len() && b[i + 1];
                let idx = (l as u8) << 2 | (c as u8) << 1 | r as u8;
                110u8 >> idx & 1 == 1
            })
            .collect()
    }

    #[test]
    fn matches_naive_rule() {
        // Pseudo-random row crossing several word boundaries.
        let mut x: u64 = 0x9E3779B97F4A7C15;
        let bits: Vec<bool> = (0..300)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x & 1 == 1
            })
            .collect();
        let mut naive = bits.clone();
        let mut row = Row::from_bits(&bits);
        for _ in 0..50 {
            naive = naive_step(&naive);
            row = row.step();
            assert_eq!(row.to_bits(), naive);
        }
    }

    #[test]
    fn single_cell_grows_left() {
        let mut bits = vec![false; 10];
        bits[8] = true;
        let row = Row::from_bits(&bits).step();
        assert_eq!(bits_to_str(&row.to_bits()), "0000000110");
    }
}
