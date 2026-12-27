// SPDX-License-Identifier: MPL-2.0
//! Numbers and texts as bytes. Reading never panics: a damaged file is `None`.

use std::ops::Range;

#[derive(Default)]
pub(crate) struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn byte(&mut self, b: u8) {
        self.bytes.push(b);
    }

    /// Seven bits per byte, the lowest ones first.
    pub fn number(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.bytes.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.bytes.push(n as u8);
    }

    pub fn length(&mut self, n: usize) {
        self.number(n as u64);
    }

    /// Small numbers of either sign stay short.
    pub fn signed(&mut self, n: i64) {
        self.number(((n << 1) ^ (n >> 63)) as u64);
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        self.length(bytes.len());
        self.bytes.extend_from_slice(bytes);
    }

    pub fn text(&mut self, text: &str) {
        self.raw(text.as_bytes());
    }
}

#[derive(Clone)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    pub fn byte(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(b)
    }

    pub fn number(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 0x7f) << shift;
            if b < 0x80 {
                return Some(n);
            }
        }
        None
    }

    pub fn length(&mut self) -> Option<usize> {
        usize::try_from(self.number()?).ok()
    }

    pub fn small(&mut self) -> Option<u32> {
        u32::try_from(self.number()?).ok()
    }

    pub fn signed(&mut self) -> Option<i64> {
        let n = self.number()?;
        Some((n >> 1) as i64 ^ -((n & 1) as i64))
    }

    pub fn raw(&mut self) -> Option<&'a [u8]> {
        let len = self.length()?;
        let end = self.at.checked_add(len)?;
        let bytes = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(bytes)
    }

    /// Like `raw`, as a place in the bytes this reader was made for.
    pub fn range(&mut self) -> Option<Range<usize>> {
        let len = self.raw()?.len();
        Some(self.at - len..self.at)
    }

    pub fn skip(&mut self, count: usize) -> Option<()> {
        self.at = self.at.checked_add(count).filter(|&at| at <= self.bytes.len())?;
        Some(())
    }

    pub fn text(&mut self) -> Option<&'a str> {
        std::str::from_utf8(self.raw()?).ok()
    }

    pub fn list<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.length()?;
        // A damaged count must not ask for all the memory there is.
        let mut out = Vec::with_capacity(count.min(self.bytes.len() - self.at));
        for _ in 0..count {
            out.push(one(self)?);
        }
        Some(out)
    }

    pub fn at_end(&self) -> bool {
        self.at == self.bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_back() {
        let numbers = [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX];
        let signed = [0, -1, 1, 63, -64, i64::MIN, i64::MAX];
        let mut w = Writer::default();
        numbers.iter().for_each(|&n| w.number(n));
        signed.iter().for_each(|&n| w.signed(n));
        w.text("grün"); // english: ok (non-ASCII test data)
        let mut r = Reader::new(&w.bytes);
        assert!(numbers.iter().all(|&n| r.number() == Some(n)));
        assert!(signed.iter().all(|&n| r.signed() == Some(n)));
        assert_eq!(r.text(), Some("grün")); // english: ok (non-ASCII test data)
        assert!(r.at_end());
        assert_eq!(r.byte(), None);
    }

    #[test]
    fn a_wrong_length_is_no_panic() {
        let mut w = Writer::default();
        w.number(u64::MAX);
        assert_eq!(Reader::new(&w.bytes).raw(), None);
        assert_eq!(Reader::new(&w.bytes).list(|r| r.byte()), None);
        assert_eq!(Reader::new(&[0xff; 12]).number(), None);
    }
}
