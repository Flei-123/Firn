// SPDX-License-Identifier: MPL-2.0
//! Parses the assembler text on several threads.
//!
//! The text is cut before `.globl` lines inside `.text`, that is between
//! functions, where no parser state crosses over: the section is `.text`, no
//! `.loc` is waiting and numeric labels (`1:`) stay inside their function. A
//! chunk that breaks one of these rules, or does not parse, sends the whole
//! text through the serial parser, which also reports errors with their lines.
//! Every function is a chunk of its own, so that it can be cached (`frag.rs`).

use super::{exits, frag, Asm, SEC_BSS, SEC_DATA, SEC_RODATA, SEC_TEXT};
use crate::fncache::asm_memo::Memo;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Smaller texts parse faster than threads start.
const MIN_BYTES: usize = 1 << 20;
/// The tables behind the last function are cut about this often.
const TAIL_BYTES: usize = 64 << 10;

/// Where a part of the text starts, and the section it starts in.
struct Cut {
    at: usize,
    section: usize,
}

/// Finds the cuts while walking over the lines of the text.
struct Cutter {
    at: Vec<Cut>,
    section: usize,
    /// Index of the last function: only behind it may a part end elsewhere.
    functions: usize,
}

impl Cutter {
    fn function(&mut self, offset: usize) {
        if self.section == SEC_TEXT && offset > 0 {
            self.at.push(Cut { at: offset, section: self.section });
            self.functions = self.at.len() - 1;
        }
    }

    /// The tables behind the last function: a cut before a label now and then.
    /// Code keeps numeric labels and a pending `.loc` across its local labels,
    /// data does not.
    fn tail(&mut self, text: &str, start: usize) {
        let mut offset = start;
        for line in text[start..].split_inclusive('\n') {
            match directive(line) {
                Some(Directive::Section(section)) => self.section = section,
                Some(Directive::Function) => self.function(offset),
                None => {
                    let is_label = line.starts_with(".L") && line.trim_ascii_end().ends_with(':');
                    let far = offset - self.at[self.at.len() - 1].at >= TAIL_BYTES;
                    if self.section != SEC_TEXT && offset > start && is_label && far {
                        self.at.push(Cut { at: offset, section: self.section });
                    }
                }
            }
            offset += line.len();
        }
    }
}

/// The lines that decide where to cut.
enum Directive {
    Section(usize),
    Function,
}

fn directive(line: &str) -> Option<Directive> {
    let s = line.trim_ascii_start();
    // nearly every directive in code is a position or a local label
    if !s.starts_with('.') || s.starts_with(".L") || s.starts_with(".loc ") {
        return None;
    }
    let mut words = s.split([' ', '\t', ',', '\n']).filter(|w| !w.is_empty());
    let section = match words.next()? {
        ".globl" => return Some(Directive::Function),
        ".section" => section_of(words.next()),
        name => section_of(Some(name)),
    };
    section.map(Directive::Section)
}

/// The directives of `text`, which starts at `offset` of the whole.
fn directives(text: &str, offset: usize) -> Vec<(usize, Directive)> {
    let mut found = Vec::new();
    let mut at = offset;
    for line in text.split_inclusive('\n') {
        found.extend(directive(line).map(|d| (at, d)));
        at += line.len();
    }
    found
}

/// The parts of the text: every function, then the tail in pieces.
fn cuts(text: &str, threads: usize) -> (Vec<Cut>, usize) {
    let tail = text.rfind("\n.globl ").map_or(0, |p| p + 1);
    let mut stretches = Vec::new();
    let mut from = 0;
    while from < tail {
        let least = (from + tail / threads + 1).min(tail);
        let to = text[least..tail].find('\n').map_or(tail, |p| least + p + 1);
        stretches.push((from, to));
        from = to;
    }
    let found = crate::parfn::map_weighted(&stretches, |_| 1, |&(from, to)| directives(&text[from..to], from));
    let mut c = Cutter { at: vec![Cut { at: 0, section: SEC_TEXT }], section: SEC_TEXT, functions: 0 };
    for (offset, d) in found.into_iter().flatten() {
        match d {
            Directive::Section(section) => c.section = section,
            Directive::Function => c.function(offset),
        }
    }
    c.tail(text, tail);
    c.at.push(Cut { at: text.len(), section: c.section });
    (c.at, c.functions)
}

fn section_of(name: Option<&str>) -> Option<usize> {
    match name? {
        ".text" => Some(SEC_TEXT),
        ".data" => Some(SEC_DATA),
        ".bss" => Some(SEC_BSS),
        ".rodata" => Some(SEC_RODATA),
        _ => None,
    }
}

fn append(into: &mut Asm, from: Asm) {
    for (to, pieces) in into.pieces.iter_mut().zip(from.pieces) {
        to.extend(pieces);
    }
    for (to, align) in into.aligns.iter_mut().zip(from.aligns) {
        *to = (*to).max(align);
    }
    into.globals.extend(from.globals);
    into.files.extend(from.files);
}

pub(super) fn parallel(text: &str, threads: usize) -> Option<Asm> {
    let (at, last_function) = cuts(text, threads);
    let memo = Memo::prepare();
    let n = at.len() - 1;
    let done: Vec<Mutex<Option<Asm>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..threads.min(n) {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= n {
                    break;
                }
                let part = &text[at[k].at..at[k + 1].at];
                // The head names the source files and the tail holds the
                // tables that refer to every function: both are built anew.
                let parsed = if k > 0 && k < last_function {
                    frag::function(part, memo.as_ref())
                } else {
                    frag::parse(part, k as u64, at[k].section, k + 1 == n)
                };
                if let Ok(mut slot) = done[k].lock() {
                    *slot = parsed;
                }
            });
        }
    });
    let mut parts: Vec<Asm> = done.into_iter().map(|m| m.into_inner().ok().flatten()).collect::<Option<_>>()?;
    for k in exits::within_reach(&parts) {
        parts[k] = frag::parse(&text[at[k].at..at[k + 1].at], k as u64, at[k].section, k + 1 == n)?;
    }
    let mut parts = parts.into_iter();
    let mut whole = parts.next()?;
    parts.for_each(|part| append(&mut whole, part));
    Some(whole)
}

/// The parsed text; the same pieces whatever `FIRN_ASM_THREADS` says.
pub(super) fn parse(text: &str) -> Result<Asm, String> {
    let threads = crate::parfn::threads_from("FIRN_ASM_THREADS");
    // With a cache even a small text goes function by function: the stored
    // fragments are what pays.
    let split = text.len() >= MIN_BYTES || Memo::prepare().is_some();
    if threads > 1 && split && std::env::var_os("FIRN_ASM_LENIENT").is_none() {
        if let Some(a) = parallel(text, threads) {
            return Ok(a);
        }
    }
    serial(text)
}

/// The reference: no folding, no cache.
pub(super) fn serial(text: &str) -> Result<Asm, String> {
    let mut a = Asm::new();
    a.feed(text)?;
    Ok(a)
}
