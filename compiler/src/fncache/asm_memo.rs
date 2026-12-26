// SPDX-License-Identifier: MPL-2.0
//! Layer 3: the assembled form of one function, keyed by its assembler text.

use super::wire::{Reader, Wire};
use super::{active, digest, mismatch, Session};
use crate::asm_x86::storable;
use crate::asm_x86::Asm;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub(crate) struct Memo {
    session: Arc<Session>,
}

impl Memo {
    /// `None` without a session. Call on the compiling thread.
    pub(crate) fn prepare() -> Option<Memo> {
        Some(Memo { session: active()? })
    }

    pub(crate) fn key(text: &str) -> u128 {
        digest(&[b"asm", text.as_bytes()])
    }

    /// The stored fragment, or `compute` (failures are never stored).
    pub(crate) fn through(&self, key: u128, compute: impl FnOnce() -> Option<Asm>) -> Option<Asm> {
        let s = &self.session;
        let found = s.pack.get(key);
        if !s.verify {
            if let Some(a) = found.and_then(decode) {
                s.asm.hit.fetch_add(1, Ordering::Relaxed);
                return Some(a);
            }
        }
        let a = compute()?;
        if !storable(&a) {
            return Some(a);
        }
        let mut result = Vec::new();
        a.put(&mut result);
        match found {
            Some(old) if s.verify => {
                if old != result {
                    mismatch("assembler", "a function");
                }
                s.asm.hit.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                s.asm.miss.fetch_add(1, Ordering::Relaxed);
                s.pack.put(key, result);
            }
        }
        Some(a)
    }
}

fn decode(data: &[u8]) -> Option<Asm> {
    let mut r = Reader::new(data);
    let a = Asm::get(&mut r)?;
    r.done().then_some(a)
}
