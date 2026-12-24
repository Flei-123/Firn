// SPDX-License-Identifier: MPL-2.0
//! Parses the assembler text on several threads.
//!
//! The text is cut before `.globl` lines inside `.text`, that is between
//! functions, where no parser state crosses over: the section is `.text`, no
//! `.loc` is waiting and numeric labels (`1:`) stay inside their function. A
//! chunk that breaks one of these rules, or does not parse, sends the whole
//! text through the serial parser, which also reports errors with their lines.

use super::{Asm, SEC_TEXT};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Smaller texts parse faster than threads start.
const MIN_BYTES: usize = 1 << 20;
/// More chunks than threads, so that one large function does not stall the rest.
const CHUNKS_PER_THREAD: usize = 4;

/// Byte offsets at which the text may be cut, about `size` bytes apart.
fn cuts(text: &str, size: usize) -> Vec<usize> {
    let mut at = vec![0];
    let mut offset = 0;
    let mut in_text = true;
    for line in text.split_inclusive('\n') {
        let s = line.trim_ascii_start();
        if s.starts_with('.') {
            let mut words = s.split([' ', '\t', ',', '\n']).filter(|w| !w.is_empty());
            match words.next() {
                Some(".text") => in_text = true,
                Some(".data" | ".bss" | ".rodata") => in_text = false,
                Some(".section") => in_text = words.next() == Some(".text"),
                Some(".globl") if in_text && offset - at[at.len() - 1] >= size => at.push(offset),
                _ => {}
            }
        }
        offset += line.len();
    }
    at.push(text.len());
    at
}

/// One chunk on its own, `None` if it is not self contained.
fn chunk(text: &str, scope: usize, last: bool) -> Option<Asm> {
    let mut a = Asm::new();
    a.scope = scope;
    debug_assert_eq!(a.cur, SEC_TEXT);
    a.feed(text).ok()?;
    let closed = a.numeric_open.is_empty() && !a.numeric_missing;
    (closed && (last || a.pending_loc.is_none())).then_some(a)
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
    let at = cuts(text, text.len() / (threads * CHUNKS_PER_THREAD));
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
                let parsed = chunk(&text[at[k]..at[k + 1]], k, k + 1 == n);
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
    if threads > 1 && text.len() >= MIN_BYTES && std::env::var_os("FIRN_ASM_LENIENT").is_none() {
        if let Some(a) = parallel(text, threads) {
            return Ok(a);
        }
    }
    let mut a = Asm::new();
    a.feed(text)?;
    Ok(a)
}
