// SPDX-License-Identifier: MPL-2.0
//! Layer 2: memo of the code generator for one function.
//!
//! `parcodegen.rs` emits every function into a private buffer with function
//! local numbers (float pool, panic messages, copy and cpuid labels) and
//! renumbers when it puts them together. That result is therefore position
//! independent and can be stored as it is.

use super::wire::{Reader, Wire};
use super::{active, digest, mismatch, Session};
use crate::fir::{Func, Op};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub(crate) struct Memo {
    session: Arc<Session>,
    context: u128,
}

/// The label and line lookups the emitter does for the names `f` mentions.
fn facts(f: &Func) -> Vec<u8> {
    let mut out = Vec::new();
    let note = |name: &String, out: &mut Vec<u8>| {
        crate::codegen_x86::label(name).put(out);
        crate::extfn::extern_link_name(name).is_some().put(out);
    };
    note(&f.name, &mut out);
    crate::dwarf::fn_line(&f.name).put(&mut out);
    for op in f.blocks.iter().flat_map(|b| b.insts.iter().map(|i| &i.op)) {
        match op {
            Op::Call { name, .. } | Op::FnRef { name } | Op::GlobalAddr { name } => note(name, &mut out),
            _ => {}
        }
    }
    out
}

impl Memo {
    /// `None` without a session or with variable debug info (its records are
    /// not part of an entry). Call on the compiling thread.
    pub(crate) fn prepare(function_sections: bool) -> Option<Memo> {
        let session = active()?;
        if crate::dwarf::with_variables() {
            return None;
        }
        // `panic_stack::wanted` decides whether `.loc` carries the inline chain.
        let state = format!(
            "sections={} checked={} gc={} stackguard={} handler={:?} stacks={}",
            function_sections,
            crate::checkmode::is_checked(),
            crate::gc::runtime_active(),
            crate::stackguard::enabled(),
            crate::panic_rt::handler(),
            crate::panic_stack::wanted(),
        );
        let context = digest(&[&session.opt_context.to_le_bytes(), state.as_bytes()]);
        Some(Memo { session, context })
    }

    /// The stored emission of `f`, or `compute` (errors are never stored).
    pub(crate) fn emit<T: Wire>(
        &self,
        tag: &[u8],
        f: &Func,
        compute: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let s = &self.session;
        let mut body = Vec::new();
        f.put(&mut body);
        let key = digest(&[tag, &self.context.to_le_bytes(), &facts(f), &body]);
        let found = s.pack.get(key);
        if !s.verify {
            if let Some(entry) = found.and_then(decode) {
                s.cg.hit.fetch_add(1, Ordering::Relaxed);
                return Ok(entry);
            }
        }
        let value = compute()?;
        let mut result = Vec::new();
        value.put(&mut result);
        match found {
            Some(old) if s.verify => {
                if old != result {
                    mismatch("code generator", &f.name);
                }
                s.cg.hit.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                s.cg.miss.fetch_add(1, Ordering::Relaxed);
                s.pack.put(key, result);
            }
        }
        Ok(value)
    }
}

/// `regalloc::frame_bytes` through the cache, for the frame budget of
/// recursive callers. The allocation interns float constants, and the order of
/// the pool shows in the output: the entry carries them and replays them.
pub(crate) fn frame_bytes(f: &Func) -> u64 {
    let Some(memo) = Memo::prepare(false) else { return crate::regalloc::frame_bytes(f) };
    let value = memo.emit(b"frame", f, || {
        let before = crate::fpool::take();
        let bytes = crate::regalloc::frame_bytes(f);
        let added = crate::fpool::take();
        intern_all(&before);
        intern_all(&added);
        Ok((bytes, added))
    });
    match value {
        Ok((bytes, added)) => {
            intern_all(&added);
            bytes
        }
        Err(_) => crate::regalloc::frame_bytes(f),
    }
}

fn intern_all(constants: &[(u64, bool)]) {
    for &(bits, single) in constants {
        crate::fpool::intern(bits, single);
    }
}

fn decode<T: Wire>(data: &[u8]) -> Option<T> {
    let mut r = Reader::new(data);
    let value = T::get(&mut r)?;
    r.done().then_some(value)
}
