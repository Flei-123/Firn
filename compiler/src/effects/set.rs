// SPDX-License-Identifier: MPL-2.0
//! A set of outside resources. The order of `NAMES` is the order in which
//! every message lists them; firnc1 (`effectset.fi`) uses the same bits.

pub(crate) const NAMES: [&str; 8] = ["fs", "net", "clock", "random", "process", "env", "ffi", "console"];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Set(u16);

impl Set {
    pub const NOTHING: Set = Set(0);
    pub const FS: Set = Set(1);
    pub const NET: Set = Set(2);
    pub const CLOCK: Set = Set(4);
    pub const RANDOM: Set = Set(8);
    pub const PROCESS: Set = Set(16);
    pub const ENV: Set = Set(32);
    pub const FFI: Set = Set(64);
    pub const CONSOLE: Set = Set(128);
    /// Something the compiler cannot resolve. Not a name a clause can use.
    pub const UNKNOWN: Set = Set(256);

    /// Bits a solver has to look at: all resources plus `UNKNOWN`.
    pub const BIT_COUNT: usize = NAMES.len() + 1;

    pub fn from_bits(bits: u16) -> Set {
        Set(bits)
    }

    pub fn bits(self) -> u16 {
        self.0
    }

    pub fn bit(index: usize) -> Set {
        Set(1 << index)
    }

    pub fn named(word: &str) -> Option<Set> {
        NAMES.iter().position(|n| *n == word).map(Set::bit)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn has(self, other: Set) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn union(self, other: Set) -> Set {
        Set(self.0 | other.0)
    }

    pub fn without(self, other: Set) -> Set {
        Set(self.0 & !other.0)
    }

    /// The indices of the bits that are set, `UNKNOWN` included.
    pub fn indices(self) -> impl Iterator<Item = usize> {
        (0..Set::BIT_COUNT).filter(move |i| self.has(Set::bit(*i)))
    }

    /// The text of a clause: `fs, net` or `nothing`.
    pub fn text(self) -> String {
        let names: Vec<&str> = NAMES.iter().enumerate().filter(|(i, _)| self.has(Set::bit(*i))).map(|(_, n)| *n).collect();
        if names.is_empty() {
            return "nothing".to_string();
        }
        names.join(", ")
    }
}
