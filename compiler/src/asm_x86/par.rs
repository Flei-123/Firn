// SPDX-License-Identifier: MPL-2.0
//! Parses the assembler text on several threads.
//!
//! The text is cut before `.globl` lines inside `.text`, that is between
//! functions, where no parser state crosses over: the section is `.text`, no
//! `.loc` is waiting and numeric labels (`1:`) stay inside their function. A
//! chunk that breaks one of these rules, or does not parse, sends the whole
//! text through the serial parser, which also reports errors with their lines.
//! Every function is a chunk of its own, so that it can be cached (`frag.rs`).

use super::{frag, Asm, SEC_BSS, SEC_DATA, SEC_RODATA, SEC_TEXT};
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

/// The parts of the text: every function, then the tail in pieces.
fn cuts(text: &str) -> (Vec<Cut>, usize) {
    let mut at = vec![Cut { at: 0, section: SEC_TEXT }];
    let mut offset = 0;
    let mut section = SEC_TEXT;
    // Index of the last function: only behind it may a part end elsewhere.
    let mut functions = 0;
    let tail = text.rfind("\n.globl ").map_or(text.len(), |p| p + 1);
    for line in text.split_inclusive('\n') {
        let s = line.trim_ascii_start();
        // nearly every directive in code is a position or a local label
        let common = s.starts_with(".loc ") || (section == SEC_TEXT && s.starts_with(".L"));
        if s.starts_with('.') && !common {
            let mut words = s.split([' ', '\t', ',', '\n']).filter(|w| !w.is_empty());
            let first = words.next();
            match first {
                Some(".text") => section = SEC_TEXT,
                Some(".data") => section = SEC_DATA,
                Some(".bss") => section = SEC_BSS,
                Some(".rodata") => section = SEC_RODATA,
                Some(".section") => section = section_of(words.next()).unwrap_or(section),
                Some(".globl") if section == SEC_TEXT && offset > 0 => {
                    at.push(Cut { at: offset, section });
                    functions = at.len() - 1;
                }
                // Code keeps numeric labels and a pending `.loc` across its
                // local labels, data does not.
                Some(l) if section != SEC_TEXT && offset > tail && line.starts_with(".L") && l.ends_with(':') => {
                    if offset - at[at.len() - 1].at >= TAIL_BYTES {
                        at.push(Cut { at: offset, section });
                    }
                }
                _ => {}
            }
        }
        offset += line.len();
    }
    at.push(Cut { at: text.len(), section });
    (at, functions)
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

fn parallel(text: &str, threads: usize) -> Option<Asm> {
    let (at, last_function) = cuts(text);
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
    let mut parts = done.into_iter().map(|m| m.into_inner().ok().flatten());
    let mut whole = parts.next()??;
    for part in parts {
        append(&mut whole, part?);
    }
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
    let mut a = Asm::new();
    a.feed(text)?;
    Ok(a)
}
