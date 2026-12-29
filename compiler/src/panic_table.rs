// SPDX-License-Identifier: MPL-2.0
//! **The panic site table**: one small record per checked operation.
//!
//! A message such as `panic: integer overflow in 'u64 + u64' at a/b.fi:12:5`
//! repeats its words and its path in thousands of sites (OpenPlan: 11685
//! messages, 1.19 MB, but 145 distinct openings and 188 files). The table
//! stores openings and paths once; the trampoline (`panic_rt.rs`,
//! `panic_rt_a64.rs`) puts the text together when a check fails.
//!
//! Two layouts, both addressed by [`intern`]'s label:
//!
//! * hosted program ([`Layout::Parts`], 12 octets): `line: u32, col: u16,
//!   file: u16, opening: u16, unsigned: u16`. `line == 0` = the opening is the
//!   whole message (a text without a position, or one that does not fit).
//! * `#[panic_handler]` / kernel profile ([`Layout::Whole`], 16 octets):
//!   `text: u32, len: u32, code: u32, unsigned: u32`. The handler receives a
//!   pointer to the finished text and may keep it, so it has to be static.

use std::cell::RefCell;
use std::fmt::Write as _;

/// One panic site as the code generators describe it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Message {
    pub(crate) text: String,
    /// `panic_rt::PANIC_*`, handed to a panic handler.
    pub(crate) code: u64,
    /// Are the two printed values to be read as unsigned?
    pub(crate) unsigned: bool,
}

#[derive(Default)]
struct Table {
    msgs: Vec<Message>,
    index: crate::fx::HashMap<String, usize>,
}

impl Table {
    fn find_or_push(&mut self, m: &Message) -> usize {
        if let Some(&i) = self.index.get(&m.text) {
            return i;
        }
        self.msgs.push(m.clone());
        self.index.insert(m.text.clone(), self.msgs.len() - 1);
        self.msgs.len() - 1
    }
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(Table::default());
}

/// Label of the `(offset, length)` pairs of the shared texts.
pub(crate) const STRINGS: &str = ".Lpanicstr";
/// Label the offsets of the texts count from.
pub(crate) const TEXTS: &str = ".Lpanictext";

/// Octets of `(index=-9223372036854775808 len=-9223372036854775808)\n` and
/// `:4294967295:65535`, rounded up.
const VALUES_ROOM: usize = 112;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layout {
    Parts,
    Whole,
}

pub(crate) fn layout() -> Layout {
    if crate::panic_rt::handler().is_some() || crate::prof::is_kernel() {
        Layout::Whole
    } else {
        Layout::Parts
    }
}

pub(crate) fn reset() {
    TABLE.with(|t| *t.borrow_mut() = Table::default());
}

/// Registers a site and returns the label of its record (`.Lpanicmsg<N>`;
/// `parcodegen.rs` renumbers it when it joins the per-function outputs).
pub(crate) fn intern(text: &str, code: u64, unsigned: bool) -> String {
    let m = Message { text: text.to_string(), code, unsigned };
    label_of(TABLE.with(|t| t.borrow_mut().find_or_push(&m)))
}

fn label_of(i: usize) -> String {
    format!(".Lpanicmsg{}", i)
}

pub(crate) fn take_local() -> Vec<Message> {
    TABLE.with(|t| std::mem::take(&mut *t.borrow_mut()).msgs)
}

pub(crate) fn merge_all(parts: &[&[Message]]) -> Vec<Vec<usize>> {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        parts.iter().map(|part| part.iter().map(|m| t.find_or_push(m)).collect()).collect()
    })
}

/// Is at least one checked operation anywhere in this compilation? Only
/// then are the trampoline and the table emitted at all.
pub fn any_registered() -> bool {
    TABLE.with(|t| !t.borrow().msgs.is_empty())
}

/// Stack room the trampoline needs to put any message of the table together.
pub(crate) fn buffer_size() -> usize {
    let longest = TABLE.with(|t| t.borrow().msgs.iter().map(|m| m.text.len()).max().unwrap_or(0));
    (longest + VALUES_ROOM).next_multiple_of(16)
}

/// `<opening><file>:<line>:<col>` taken apart; `None` when the text has
/// another shape or a number does not fit its field.
pub(crate) fn split(text: &str) -> Option<(&str, &str, u32, u16)> {
    let mut it = text.rsplitn(3, ':');
    let (col, line, rest) = (it.next()?, it.next()?, it.next()?);
    let at = rest.find(" at ")? + " at ".len();
    let (l, c) = (line.parse::<u32>().ok()?, col.parse::<u16>().ok()?);
    let exact = at < rest.len() && l != 0 && l.to_string() == line && c.to_string() == col;
    exact.then_some((&rest[..at], &rest[at..], l, c))
}

/// Distinct texts in the order of first use.
#[derive(Default)]
pub(crate) struct Pool<'a> {
    pub(crate) texts: Vec<&'a str>,
    index: crate::fx::HashMap<&'a str, usize>,
}

impl<'a> Pool<'a> {
    pub(crate) fn id(&mut self, s: &'a str) -> u16 {
        let next = self.texts.len();
        let id = *self.index.entry(s).or_insert(next);
        if id == next {
            self.texts.push(s);
        }
        u16::try_from(id).expect("more than 65535 distinct panic texts")
    }

    fn offsets(&self) -> Vec<usize> {
        let ends = self.texts.iter().scan(0, |end, s| {
            *end += s.len();
            Some(*end)
        });
        std::iter::once(0).chain(ends).collect()
    }
}

/// The table in `.rodata`. `words` come first in the string table, so their
/// ids are their positions in the slice (the trampoline names them); `extra`
/// follows them (the stack table refers to it by position).
pub(crate) fn rodata_asm(words: &[&str], extra: &[String]) -> String {
    let mut out = format!("{}\n    .balign 4\n", crate::target::rodata());
    TABLE.with(|t| match layout() {
        Layout::Parts => parts_asm(&t.borrow().msgs, words, extra, &mut out),
        Layout::Whole => whole_asm(&t.borrow().msgs, &mut out),
    });
    out.push_str(".text\n");
    out
}

fn parts_asm(msgs: &[Message], words: &[&str], extra: &[String], out: &mut String) {
    let mut pool = Pool::default();
    for w in words.iter().copied().chain(extra.iter().map(String::as_str)) {
        pool.id(w);
    }
    for (i, m) in msgs.iter().enumerate() {
        let (opening, file, line, col) = match split(&m.text) {
            Some((o, f, l, c)) => (pool.id(o), pool.id(f), l, c),
            None => (pool.id(&m.text), 0, 0, 0),
        };
        let _ = writeln!(out, "{}:\n    .long {}", label_of(i), line);
        let _ = writeln!(out, "    .short {}, {}, {}, {}", col, file, opening, u8::from(m.unsigned));
    }
    let _ = writeln!(out, "{}:", STRINGS);
    for (s, at) in pool.texts.iter().zip(pool.offsets()) {
        let _ = writeln!(out, "    .long {}, {}", at, s.len());
    }
    texts_asm(pool.texts.iter().copied(), out);
}

fn texts_asm<'a>(texts: impl Iterator<Item = &'a str>, out: &mut String) {
    let _ = writeln!(out, "{}:", TEXTS);
    for s in texts {
        let _ = writeln!(out, "    .ascii \"{}\"", crate::fir::asm_escape(s));
    }
}

fn whole_asm(msgs: &[Message], out: &mut String) {
    let mut at = 0;
    for (i, m) in msgs.iter().enumerate() {
        let _ = writeln!(out, "{}:", label_of(i));
        let _ = writeln!(out, "    .long {}, {}, {}, {}", at, m.text.len(), m.code, u8::from(m.unsigned));
        at += m.text.len();
    }
    texts_asm(msgs.iter().map(|m| m.text.as_str()), out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_comes_apart_and_goes_back_together() {
        for text in [
            "panic: integer overflow in 'u64 + u64' at /a/b at c.fi:12:5",
            "panic: index out of bounds in '[u8; 4]' at C:\\x\\y.fi:4000000000:65535",
        ] {
            let (o, f, l, c) = split(text).expect("splits");
            assert_eq!(format!("{}{}:{}:{}", o, f, l, c), text);
        }
    }

    #[test]
    fn what_does_not_fit_stays_whole() {
        for text in ["panic: no position", "panic: x at a.fi:1:70000", "panic: x at a.fi:0:1", "panic: x at a.fi:01:1", "panic: x at :1:1"] {
            assert!(split(text).is_none(), "{}", text);
        }
    }

    #[test]
    fn texts_are_stored_once() {
        reset();
        for (l, op) in [(1, '+'), (2, '+'), (3, '-')] {
            intern(&format!("panic: overflow in 'u8 {} u8' at lib/a.fi:{}:9", op, l), 1, true);
        }
        let s = rodata_asm(&[" (a="], &[]);
        reset();
        assert_eq!(s.matches("lib/a.fi").count(), 1, "{}", s);
        assert_eq!(s.matches("'u8 + u8'").count(), 1, "{}", s);
        assert!(s.contains("    .long 2\n    .short 9, 2, 1, 1\n"), "{}", s);
    }
}
