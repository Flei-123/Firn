// SPDX-License-Identifier: MPL-2.0
//! `--race=warn|error|off`: a `static mut` of the program that two threads can reach
//! while one of them writes it (docs/THREADS.md).
//!
//! `trace` reads off each function what it does with these statics, `walk` follows the
//! calls from `main` and from every thread start and records who touches which static;
//! `verdict` decides which of them are races.
//!
//! Twin: `lib/firnc1/racecheck.fi`.

mod steps;
mod trace;
mod traces;
mod verdict;
mod walk;

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

use crate::ast::Program;
use crate::diag::Span;
use crate::fx::HashSet;
use crate::recheck;
use crate::sema::Checker;

pub(crate) const ALLOWED: &str = "off, warn, error";

const OFF: u8 = 0;
const WARN: u8 = 1;
const ERROR: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(WARN);

static USER_FILES: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub(crate) fn parse(v: &str) -> Option<u8> {
    match v {
        "off" => Some(OFF),
        "warn" => Some(WARN),
        "error" => Some(ERROR),
        _ => None,
    }
}

pub(crate) fn set_mode(mode: u8) {
    MODE.store(mode, Ordering::Relaxed);
}

/// Only the statics declared in these files are reported.
pub(crate) fn set_user_files(ids: impl IntoIterator<Item = u32>) {
    *USER_FILES.lock().unwrap_or_else(|e| e.into_inner()) = Some(ids.into_iter().collect());
}

fn is_own(file: u32) -> bool {
    let files = USER_FILES.lock().unwrap_or_else(|e| e.into_inner());
    files.as_ref().is_none_or(|f| f.contains(&file))
}

pub(crate) fn hook_check(ck: &mut Checker, prog: &Program) {
    let mode = MODE.load(Ordering::Relaxed);
    if mode == OFF {
        return;
    }
    let statics: HashSet<&str> =
        prog.statics.iter().filter(|s| s.mutable && is_own(s.span.file)).map(|s| s.name.as_str()).collect();
    if statics.is_empty() {
        return;
    }
    let mut traces = traces::collect(ck, prog, &statics);
    let is_new = traces::note(prog, &traces);
    if recheck::partial() {
        if !is_new {
            return;
        }
        if recheck::had_global_warning() {
            return recheck::want_full("a race that was found may be gone");
        }
        traces::complete(&mut traces);
    }
    for race in verdict::races(&walk::walk(&traces)) {
        if recheck::partial() {
            return recheck::want_full("a race that an unchanged function may be part of");
        }
        report(ck, mode, &race.name, race.span);
    }
}

fn report(ck: &mut Checker, mode: u8, name: &str, span: Span) {
    let message = format!("'{name}' is shared between threads and written without a lock");
    let help = "use an 'Atomic' or a 'Mutex' (std.sync), or write it before the first thread starts";
    if mode == ERROR {
        ck.dg.error_note(span, message, help);
        return;
    }
    recheck::note_global_warning(&message);
    ck.dg.warn(span, message);
}
