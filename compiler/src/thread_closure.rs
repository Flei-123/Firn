// SPDX-License-Identifier: MPL-2.0
//! Closures that run on another thread (`std.thread`, docs/THREADS.md).
//!
//! A closure written at a call of a thread sink gets a record outside the collected
//! heap (`Storage::Thread`). The record is owned by the one run of the closure: its
//! body drops what was moved into it and releases it at every exit.
//!
//! Twin: `lib/firnc1/threadclos.fi`.

use std::cell::RefCell;

use crate::ast::{Expr, ExprKind, LambdaDecl};
use crate::fir::{FTy, Op, Val};
use crate::fx::{HashMap, HashSet};
use crate::lower::{Deferred, Lower};
use crate::sema::Checker;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// the thread may outlive the function: captures are copied or moved in
    Detached,
    /// the thread is joined before the function goes on: owners are borrowed
    Scoped,
}

/// Functions whose LAST argument runs on a new thread.
const SINKS: &[(&str, Mode)] = &[("thread__spawn_unit", Mode::Detached), ("thread__ThreadScope__spawn", Mode::Scoped)];

/// `std.thread.spawn` is generic: its instances are named without the module.
const SPAWN: &str = "spawn";

/// `std.thread.scope`: the threads started in its body are joined after the body ended.
const SCOPE: &str = "thread__scope";

const RECORD_ALLOC: &str = "thread__record_alloc";
const RECORD_FREE: &str = "thread__record_free";

thread_local! {
    static CLOSURES: RefCell<HashMap<u32, Mode>> = RefCell::new(HashMap::default());
    static SCOPE_BODIES: RefCell<HashSet<u32>> = RefCell::new(HashSet::default());
}

fn is_spawn_instance(function: &str) -> bool {
    function.strip_prefix(SPAWN).is_some_and(|rest| rest.starts_with("__"))
}

/// The mode of a sink, in a program that has `std.thread`.
fn sink_mode(ck: &Checker, function: &str) -> Option<Mode> {
    if !ck.fns.contains_key(RECORD_ALLOC) {
        return None;
    }
    if is_spawn_instance(function) {
        return Some(Mode::Detached);
    }
    SINKS.iter().find(|(n, _)| function == *n).map(|(_, m)| *m)
}

pub(crate) fn is_sink(ck: &Checker, function: &str) -> bool {
    sink_mode(ck, function).is_some()
}

pub(crate) fn mode_of(id: u32) -> Option<Mode> {
    CLOSURES.with(|c| c.borrow().get(&id).copied())
}

/// The names a closure takes to a thread that may outlive the function.
pub(crate) fn detached_captures(id: u32) -> Vec<String> {
    if mode_of(id) != Some(Mode::Detached) {
        return Vec::new();
    }
    let info = crate::fnval::closure_info(id);
    info.into_iter().flat_map(|i| i.captures).map(|c| c.name).collect()
}

pub(crate) fn is_scope_body(id: u32) -> bool {
    SCOPE_BODIES.with(|s| s.borrow().contains(&id))
}

/// Hook of the type check, before the arguments of a call are typed.
pub(crate) fn note_call(ck: &mut Checker, function: &str, args: &[Expr]) {
    if function == SCOPE {
        if let Some(ExprKind::Lambda(d)) = args.last().map(|a| &a.kind) {
            SCOPE_BODIES.with(|s| s.borrow_mut().insert(d.id));
        }
        return;
    }
    let Some(mode) = sink_mode(ck, function) else { return };
    let Some(arg) = args.last() else { return };
    match &arg.kind {
        ExprKind::Lambda(d) => note_lambda(ck, d, mode),
        ExprKind::Ident(n) if ck.lookup_var(n).is_none() && ck.fns.contains_key(n) => {}
        _ => ck.dg.error_note(
            arg.span,
            "a thread takes the closure written at the call, or the name of a function".to_string(),
            "a stored function value may keep its record on the heap of this thread",
        ),
    }
}

fn note_lambda(ck: &mut Checker, d: &LambdaDecl, mode: Mode) {
    if d.heap {
        ck.dg.error(d.span, "a 'gc' closure cannot be sent to another thread".to_string());
    }
    CLOSURES.with(|c| c.borrow_mut().insert(d.id, mode));
}

/// The call that stands in for `spawn` when the closure has no result.
pub(crate) fn unit_variant(function: &str) -> Option<&'static str> {
    (function == SPAWN).then_some("thread__spawn_unit")
}

fn collected(lo: &Lower) -> bool {
    lo.info.fns.contains_key("gc_root_add")
}

/// A fresh record; `record_alloc` never returns 0.
pub(crate) fn alloc_record(lo: &mut Lower, size: u64) -> Val {
    let n = lo.constant(FTy::U64, size as i128);
    lo.push(FTy::Ptr, Op::Call { name: RECORD_ALLOC.to_string(), args: vec![n] })
}

/// The filled record is raw memory: the collector learns what it may point to.
pub(crate) fn publish_record(lo: &mut Lower, record: Val, size: u64) {
    if !collected(lo) {
        return;
    }
    let n = lo.constant(FTy::U64, size as i128);
    let rast = lo.constant(FTy::U64, 0);
    lo.push_void(FTy::Void, Op::Call { name: "gc_root_add".to_string(), args: vec![record, n, rast] });
}

/// What the body of a thread closure owes at its exits. The entries run backwards, so
/// the moved values die before their record.
pub(crate) fn exit_duties(lo: &mut Lower, function: &str, env: Val, duties: &mut Vec<Deferred>) {
    let Some(id) = function.strip_prefix("__closure#").and_then(|n| n.parse::<u32>().ok()) else { return };
    let Some(info) = crate::fnval::closure_info(id) else { return };
    if info.storage != crate::capture::Storage::Thread {
        return;
    }
    duties.push(Deferred::ThreadRecord(env, info.size));
    for c in info.captures.iter().filter(|c| c.mode == crate::capture::Mode::Move) {
        if lo.needs_drop(&c.ty) {
            let addr = lo.ptradd_const(env, c.off);
            duties.push(Deferred::Drop(addr, c.ty.clone()));
        }
    }
}

pub(crate) fn release_record(lo: &mut Lower, record: Val, size: u64) {
    if collected(lo) {
        lo.push_void(FTy::Void, Op::Call { name: "gc_root_del".to_string(), args: vec![record] });
    }
    let n = lo.constant(FTy::U64, size as i128);
    lo.push_void(FTy::Void, Op::Call { name: RECORD_FREE.to_string(), args: vec![record, n] });
}
