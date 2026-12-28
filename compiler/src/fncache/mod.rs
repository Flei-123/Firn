// SPDX-License-Identifier: MPL-2.0
//! Function cache: a changed file only pays for the functions that changed
//! (docs/CACHE.md, "Function cache").
//!
//! `open` before the optimizer, `close` after the code generator. In between
//! `opt_memo` (layer 1) and `cg_memo` (layer 2) answer per function. Both are
//! exact because a key holds the whole input of the step: the function itself,
//! the build identity and every program wide fact the step asks about it.

pub(crate) mod asm_memo;
pub(crate) mod cg_memo;
mod fir_codec;
pub(crate) mod opt_memo;
mod mapped;
mod pack;
pub(crate) mod wire;

use crate::keyhash::KeyHasher;
use crate::opt::OptConfig;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

static SESSION: RwLock<Option<Arc<Session>>> = RwLock::new(None);

#[derive(Default)]
struct Counters {
    hit: AtomicUsize,
    miss: AtomicUsize,
}

impl Counters {
    fn report(&self, layer: &str) {
        let hit = self.hit.load(Ordering::Relaxed);
        let miss = self.miss.load(Ordering::Relaxed);
        if hit + miss > 0 {
            crate::buildcache::log(&format!("fn {} hit={} miss={}", layer, hit, miss));
        }
    }
}

pub(crate) struct Session {
    pack: pack::Pack,
    /// Digest of everything global the optimizer depends on.
    opt_context: u128,
    identity: String,
    verify: bool,
    opt: Counters,
    cg: Counters,
    asm: Counters,
}

fn switched_on(var: &str) -> bool {
    std::env::var_os(var).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Off by switch, under profiling (the passes must really run) and with a PGO
/// profile (weights are program wide facts the keys do not hold).
fn wanted() -> bool {
    std::env::var_os("FIRN_FNCACHE").map_or(true, |v| v != "0")
        && std::env::var_os("FIRN_PASS_TIMINGS").is_none()
        && !crate::pgo::active()
}

/// Digest of the parts, each preceded by its length so that they cannot run
/// into each other.
fn digest(parts: &[&[u8]]) -> u128 {
    let mut h = KeyHasher::new();
    for p in parts {
        h.push(&(p.len() as u64).to_le_bytes());
        h.push(p);
    }
    h.value()
}

/// Loads the entries of this build identity. Call on the compiling thread,
/// after lowering (profile and target are then final).
pub(crate) fn open(dir: &Path, identity: String, cfg: &OptConfig) {
    if !wanted() {
        return;
    }
    let state = format!("{:?} {:?} kernel={}", cfg, crate::target::state(), crate::prof::is_kernel());
    let session = Session {
        pack: pack::Pack::load(dir, &identity),
        opt_context: digest(&[identity.as_bytes(), state.as_bytes()]),
        identity,
        verify: switched_on("FIRN_FNCACHE_VERIFY"),
        opt: Counters::default(),
        cg: Counters::default(),
        asm: Counters::default(),
    };
    if let Ok(mut s) = SESSION.write() {
        *s = Some(Arc::new(session));
    }
}

/// Is a session running (layer 2 then wants the per function emitter)?
pub(crate) fn is_open() -> bool {
    active().is_some()
}

fn active() -> Option<Arc<Session>> {
    SESSION.read().ok()?.clone()
}

/// Writes the entries back and ends the session.
pub(crate) fn close() {
    let Some(session) = SESSION.write().ok().and_then(|mut s| s.take()) else { return };
    session.opt.report("opt");
    session.cg.report("cg");
    session.asm.report("asm");
    session.pack.save();
}

/// `FIRN_FNCACHE_VERIFY=1`: a hit that differs from the recomputation is a
/// compiler bug, so it stops the build.
fn mismatch(layer: &str, function: &str) -> ! {
    eprintln!("error: fncache verify: {} result differs for @{}", layer, function);
    std::process::exit(70);
}
