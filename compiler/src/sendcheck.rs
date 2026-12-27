//! What may be handed to another thread (the `Send` side of SPEC 5.4).
//!
//! `SEND_SINKS` names the primitives. A function that passes its parameter on
//! to one of them is a sink itself, so helpers and new thread APIs built on
//! top of the table need no entry of their own.

use crate::ast::{Expr, ExprKind, FnDecl, Program};
use crate::callgraph::CallGraph;
use crate::diag::Span;
use crate::fx::HashMap;
use crate::gc;
use crate::recheck::{self, Topic};
use crate::refparam::walk_exprs;
use crate::sema::Checker;
use crate::sendraw::{is_unsafe_call, RawTypes};
use crate::types::{Type, TypeCtx};
use std::sync::atomic::{AtomicBool, Ordering};

const SEND_SINKS: &[(&str, &[usize])] = &[
    ("thread_start", &[1]),
    ("jobs__spawn", &[2]),
    ("jobs__parallel_for", &[5]),
    ("pool__submit", &[2]),
    ("chan__chan_send1", &[1]),
    ("chan__chan_send", &[1]),
    ("chan__chan_try_send", &[1]),
    ("jobs__parallel_each", &[3]),
    ("jobs__group_go", &[6]),
    ("pool__run_all", &[2]),
];

/// Reference counters without atomics: two threads would lose updates. `Arc` is the shared form.
const UNSYNCED_COUNTERS: &[&str] = &["RefCount__", "WeakRef__"];

/// Sinks that copy the bytes behind their pointer: only those reach the other thread.
const COPYING_SINKS: &[&str] = &["chan__chan_send", "chan__chan_try_send"];

const MAX_DEPTH: u32 = 32;
const MAX_POINTER_HOPS: u32 = 2;

pub(crate) const ALLOWED: &str = "off, on";

static ENABLED: AtomicBool = AtomicBool::new(true);

pub(crate) fn parse(v: &str) -> Option<bool> {
    match v {
        "off" => Some(false),
        "on" => Some(true),
        _ => None,
    }
}

pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

fn strip_casts(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(inner, _) => strip_casts(inner),
        _ => e,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Reason {
    Collected,
    Counted,
}

impl Reason {
    fn text(self) -> &'static str {
        match self {
            Reason::Collected => "a collector object could be changed by two threads at once",
            Reason::Counted => "its reference counter is not atomic, use an 'Arc'",
        }
    }
}

/// Why a value of this type must stay in its thread, if it must.
fn bound_to_thread(tcx: &TypeCtx, t: &Type, depth: u32, hops: u32) -> Option<Reason> {
    if depth > MAX_DEPTH {
        return None;
    }
    if gc::is_gc_ref(t) {
        return Some(Reason::Collected);
    }
    match t {
        Type::Struct(i) => {
            let s = tcx.structs.get(*i)?;
            if UNSYNCED_COUNTERS.iter().any(|p| s.name.starts_with(p)) {
                return Some(Reason::Counted);
            }
            s.fields.iter().find_map(|f| bound_to_thread(tcx, &f.ty, depth + 1, hops))
        }
        Type::Array(inner, _) => bound_to_thread(tcx, inner, depth + 1, hops),
        Type::Ptr { inner, .. } if hops < MAX_POINTER_HOPS => bound_to_thread(tcx, inner, depth + 1, hops + 1),
        _ => None,
    }
}

/// Without such a type in the program there is nothing to find.
fn has_bound_types(tcx: &TypeCtx) -> bool {
    tcx.structs.iter().any(|s| s.name.starts_with("gc ") || UNSYNCED_COUNTERS.iter().any(|p| s.name.starts_with(p)))
}

/// Which arguments of a function end up in another thread.
struct Sinks<'a> {
    ck: &'a Checker<'a>,
    funcs: HashMap<&'a str, &'a FnDecl>,
    known: HashMap<&'a str, Vec<usize>>,
    /// An `unsafe` helper of the program has taken over the hand-over of a raw pointer.
    stop_at_unsafe: bool,
}

impl<'a> Sinks<'a> {
    fn new(ck: &'a Checker<'a>, prog: &'a Program, calls: &CallGraph, stop_at_unsafe: bool) -> Self {
        let mut known: HashMap<&'a str, Vec<usize>> = HashMap::default();
        for (name, args) in SEND_SINKS {
            known.insert(name, args.to_vec());
        }
        let mut funcs: HashMap<&'a str, &'a FnDecl> = HashMap::default();
        for f in &prog.funcs {
            funcs.entry(f.name.as_str()).or_insert(f);
        }
        let mut sinks = Sinks { ck, funcs, known, stop_at_unsafe };
        for i in calls.order() {
            sinks.of(&prog.funcs[i].name);
        }
        sinks
    }

    fn of_call(&mut self, name: &str, args: &[Expr]) -> Vec<usize> {
        let ck = self.ck;
        match crate::impls::call_target(&ck.tcx, &ck.fns, &ck.expr_types, name, args) {
            Some(full) => self.of(&full),
            None => Vec::new(),
        }
    }

    fn of(&mut self, name: &str) -> Vec<usize> {
        if let Some(k) = self.known.get(name) {
            return k.clone();
        }
        let Some((&key, &f)) = self.funcs.get_key_value(name) else { return Vec::new() };
        // A call back into its own group finds this empty entry: it adds nothing new.
        self.known.insert(key, Vec::new());
        // A library helper answers for its own raw pointers; only the program's helpers pass the duty on.
        if self.stop_at_unsafe && !crate::unsafety::is_user_file(f.span.file) {
            return Vec::new();
        }
        let topic = if self.stop_at_unsafe { Topic::RawSends } else { Topic::Sends };
        let mut found: Vec<usize> = recheck::fact_of(topic, f).iter().map(|&i| i.into()).collect();
        if f.has_body() && !f.params.is_empty() {
            walk_exprs(&f.body, &mut |e| self.passed_on(f, e, &mut found));
        }
        recheck::note(topic, key, || found.iter().map(|&i| i as u8).collect());
        self.known.insert(key, found.clone());
        found
    }

    fn passed_on(&mut self, f: &FnDecl, e: &Expr, found: &mut Vec<usize>) {
        let ExprKind::Call(name, args, _) = &e.kind else { return };
        if self.stop_at_unsafe && is_unsafe_call(e.id) && crate::unsafety::is_user_file(e.span.file) {
            return;
        }
        for i in self.of_call(name, args) {
            let Some(ExprKind::Ident(n)) = args.get(i).map(|a| &strip_casts(a).kind) else { continue };
            if let Some(p) = f.params.iter().position(|p| p.name == *n) {
                if !found.contains(&p) {
                    found.push(p);
                }
            }
        }
    }
}

fn gc_capture(tcx: &TypeCtx, e: &Expr) -> Option<String> {
    let ExprKind::Lambda(decl) = &strip_casts(e).kind else { return None };
    let info = crate::fnval::closure_info(decl.id)?;
    info.captures.iter().find(|c| bound_to_thread(tcx, &c.ty, 0, 0) == Some(Reason::Collected)).map(|c| c.name.clone())
}

fn check_call(ck: &Checker, sinks: &mut Sinks, name: &str, args: &[Expr], errors: &mut Vec<(Span, String)>) {
    let indexes = sinks.of_call(name, args);
    if indexes.is_empty() {
        return;
    }
    for arg in args {
        if let Some(captured) = gc_capture(&ck.tcx, arg) {
            let msg = format!(
                "this closure captures '{captured}', a collector object, and cannot be sent to another thread"
            );
            errors.push((arg.span, msg));
        }
    }
    for i in indexes {
        let Some(source) = args.get(i).map(strip_casts) else { continue };
        let Some(t) = ck.expr_types.get(source.id as usize) else { continue };
        if let Some(why) = bound_to_thread(&ck.tcx, t, 0, 0) {
            let msg = format!("'{}' cannot be sent to another thread: {}", ck.tcx.name_of(t), why.text());
            errors.push((source.span, msg));
        }
    }
}

fn raw_message(tcx: &TypeCtx, t: &Type) -> String {
    format!("'{}' holds a raw pointer and reaches another thread: hand it over inside 'unsafe'", tcx.name_of(t))
}

/// Arguments and closure captures of one call that carry a raw pointer to a thread.
fn check_raw(ck: &Checker, raw: &RawTypes, sinks: &mut Sinks, f: &FnDecl, call: &Expr, errors: &mut Vec<(Span, String)>) {
    let ExprKind::Call(name, args, _) = &call.kind else { return };
    if is_unsafe_call(call.id) || !crate::unsafety::is_user_file(call.span.file) {
        return;
    }
    let target = crate::impls::call_target(&ck.tcx, &ck.fns, &ck.expr_types, name, args);
    let copies = target.as_deref().is_some_and(|t| COPYING_SINKS.contains(&t));
    let indexes = sinks.of_call(name, args);
    for i in &indexes {
        let Some(source) = args.get(*i).map(strip_casts) else { continue };
        let Some(t) = ck.expr_types.get(source.id as usize) else { continue };
        let payload = match t {
            Type::Ptr { inner, .. } if copies => inner,
            _ => t,
        };
        // A collector object or counter is reported with its own reason.
        if bound_to_thread(&ck.tcx, t, 0, 0).is_none() && raw.holds_raw(payload) {
            errors.push((source.span, raw_message(&ck.tcx, t)));
        }
    }
    let closure_sink = target.is_some_and(|t| crate::thread_closure::is_sink(ck, &t));
    for arg in args.iter().filter(|_| closure_sink || !indexes.is_empty()) {
        if let Some(captured) = raw_capture(raw, f, arg) {
            let msg = format!(
                "this closure captures '{captured}', which holds a raw pointer, and reaches another thread: hand it over inside 'unsafe'"
            );
            errors.push((arg.span, msg));
        }
    }
}

fn raw_capture(raw: &RawTypes, f: &FnDecl, e: &Expr) -> Option<String> {
    let ExprKind::Lambda(decl) = &strip_casts(e).kind else { return None };
    let info = crate::fnval::closure_info(decl.id)?;
    // A scoped thread is joined before the function goes on, so a reference parameter stays valid.
    let scoped = crate::thread_closure::mode_of(decl.id) == Some(crate::thread_closure::Mode::Scoped);
    let is_reference = |c: &str, t: &Type| {
        matches!(t, Type::Ptr { reference: true, .. }) || (scoped && f.params.iter().any(|p| p.name == c && p.refk != 0))
    };
    info.captures.iter().find(|c| !is_reference(&c.name, &c.ty) && raw.holds_raw(&c.ty)).map(|c| c.name.clone())
}

pub(crate) fn hook_check(ck: &mut Checker, prog: &Program, calls: &CallGraph) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let mut errors: Vec<(Span, String)> = Vec::new();
    let bound = has_bound_types(&ck.tcx);
    let raw = RawTypes::new(ck, prog);
    let mut sinks = Sinks::new(ck, prog, calls, false);
    let mut raw_sinks = Sinks::new(ck, prog, calls, true);
    for f in prog.funcs.iter().filter(|f| f.has_body()) {
        walk_exprs(&f.body, &mut |e| {
            if let ExprKind::Call(name, args, _) = &e.kind {
                if bound {
                    check_call(ck, &mut sinks, name, args, &mut errors);
                }
                check_raw(ck, &raw, &mut raw_sinks, f, e, &mut errors);
            }
        });
    }
    errors.sort_by_key(|(s, _)| (s.file, s.line, s.col));
    errors.dedup_by(|a, b| a.0.line == b.0.line && a.0.col == b.0.col);
    for (span, msg) in errors {
        ck.dg.error(span, msg);
    }
}
