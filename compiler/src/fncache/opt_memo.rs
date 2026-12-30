// SPDX-License-Identifier: MPL-2.0
//! Layer 1: memo of the per function steps of the optimizer
//! (`opt::optimize_func` and the chain of `opt_late.rs`).
//!
//! `parfn.rs` documents that step as a pure function of the body, the config
//! and four pieces of program wide state. The state is put into the key per
//! name the body mentions, so an unrelated new global or function does not
//! invalidate the others. When a callee changes, only the callers that inlined
//! it get another body after inlining, so no dependency graph is needed.

use super::wire::{Reader, Wire};
use super::{active, digest, mismatch};
use crate::fir::{Func, Op};
use crate::opt::OptStats;
use std::sync::atomic::Ordering;

struct Entry {
    /// `None`: the step left the body as it was
    func: Option<Func>,
    stats: OptStats,
    unsettled: bool,
    touched: bool,
}

/// What the passes ask the program about the names in `f`.
fn facts(f: &Func) -> Vec<u8> {
    let taken = crate::gtaken::get();
    let captures = crate::nocapture::get();
    let mut out = Vec::new();
    crate::ivsr::touched_contains(&f.name).put(&mut out);
    for op in f.blocks.iter().flat_map(|b| b.insts.iter().map(|i| &i.op)) {
        match op {
            Op::Call { name, args } => {
                crate::rangecheck::len_getter(name).put(&mut out);
                for arg in 0..args.len() {
                    crate::nocapture::keeps(&captures, name, arg).put(&mut out);
                }
            }
            Op::GlobalAddr { name } => {
                crate::statics::rodata_size(name).put(&mut out);
                taken.as_ref().map(|t| t.contains(name)).put(&mut out);
            }
            _ => {}
        }
    }
    out
}

/// The body is written only if the step changed it (an `Option<Func>` on the wire): many come
/// out of a step as they went in, and then a hit has nothing to decode.
fn encode(f: &Func, before: &[u8], stats: &OptStats, unsettled: bool) -> Vec<u8> {
    let mut after = Vec::new();
    f.put(&mut after);
    let mut out = Vec::new();
    let is_changed = after != before;
    is_changed.put(&mut out);
    if is_changed {
        out.append(&mut after);
    }
    stats.put(&mut out);
    unsettled.put(&mut out);
    crate::ivsr::touched_contains(&f.name).put(&mut out);
    out
}

fn decode(data: &[u8]) -> Option<Entry> {
    let mut r = Reader::new(data);
    let entry = Entry {
        func: Wire::get(&mut r)?,
        stats: Wire::get(&mut r)?,
        unsettled: Wire::get(&mut r)?,
        touched: Wire::get(&mut r)?,
    };
    r.done().then_some(entry)
}

/// Runs `step` on `f`, or replays its recorded effects: the new body, the
/// statistics, the "did not settle" flag and the `ivsr` mark.
pub(crate) fn memo(
    tag: &[u8],
    f: &mut Func,
    stats: &mut OptStats,
    unsettled: &mut bool,
    step: impl FnOnce(&mut Func, &mut OptStats, &mut bool),
) {
    let Some(s) = active() else { return step(f, stats, unsettled) };
    let mut body = Vec::new();
    f.put(&mut body);
    let key = digest(&[tag, &s.opt_context.to_le_bytes(), &facts(f), &body]);
    let found = s.pack.get(key);
    if !s.verify {
        if let Some(e) = found.and_then(decode) {
            s.opt.hit.fetch_add(1, Ordering::Relaxed);
            return replay(e, f, stats, unsettled);
        }
    }
    let mut delta = OptStats::default();
    step(f, &mut delta, unsettled);
    stats.add(&delta);
    let result = encode(f, &body, &delta, *unsettled);
    match found {
        Some(old) if s.verify => {
            if old != result {
                mismatch("optimizer", &f.name);
            }
            s.opt.hit.fetch_add(1, Ordering::Relaxed);
        }
        _ => {
            s.opt.miss.fetch_add(1, Ordering::Relaxed);
            s.pack.put(key, result);
        }
    }
}

fn replay(e: Entry, f: &mut Func, stats: &mut OptStats, unsettled: &mut bool) {
    *unsettled = e.unsettled;
    stats.add(&e.stats);
    if e.touched {
        crate::ivsr::touched_insert(&f.name);
    }
    if let Some(func) = e.func {
        *f = func;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{FTy, Term};

    #[test]
    fn only_a_changed_body_is_stored() {
        let mut f = Func::new("f", Vec::new(), FTy::Void);
        f.set_term(0, Term::Ret(None));
        let mut body = Vec::new();
        f.put(&mut body);
        let read = |before: &[u8]| decode(&encode(&f, before, &OptStats::default(), false)).expect("readable");
        assert!(read(&body).func.is_none());
        assert!(read(&[]).func.is_some());
    }
}
