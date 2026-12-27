// SPDX-License-Identifier: MPL-2.0
//! Follows the program in execution order, from `main` and then from every thread
//! start, and records each unlocked access to a watched static.
//!
//! "Locked" is lexical: between `thread_lock` and `thread_unlock`, and in the rest of a
//! block that binds a guard of a `Mutex` or `RwLock`.

use crate::ast::{Block, Expr, ExprKind, FnDecl, LambdaDecl, Program, Stmt, UnOp};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::sema::Checker;
use crate::sema_match::MatchInfo;
use crate::types::Type;

pub(super) const MAIN: usize = 0;

/// The function the runtime runs on a thread of `thread_start`.
const THREAD_WORK: &str = "__thread_work";
const LOCK: &[&str] = &["thread_lock", "__thread_lock", "__thread_lock_raw"];
const UNLOCK: &[&str] = &["thread_unlock", "__thread_unlock", "__thread_unlock_raw"];
/// Calls whose address arguments are synchronisation words, not data.
const SYNC_PREFIXES: &[&str] = &["__atomic_", "__thread_futex", "thread_lock", "thread_unlock"];
/// Calls that run a function value they are given on another thread.
const WORKER_APIS: &[&str] = &["pool__submit", "pool__run_all", "jobs__spawn", "jobs__parallel_for", "jobs__parallel_each", "jobs__group_go"];
const JOINS: &[&str] = &["thread_wait", "thread__Task__join", "pool__wait_idle", "pool__shutdown"];

/// Does a call of this name change which threads run?
pub(super) fn starts_or_joins(name: &str) -> bool {
    matches!(name, "thread_start" | "thread_start_wasm") || WORKER_APIS.contains(&name) || JOINS.contains(&name)
}

pub(super) struct Access {
    pub(super) name: String,
    pub(super) thread: usize,
    pub(super) write: bool,
    /// in `main`: while threads may be running
    pub(super) concurrent: bool,
    pub(super) span: Span,
}

#[derive(Default)]
pub(super) struct Found {
    pub(super) accesses: Vec<Access>,
    /// instances of thread `i + 1`
    threads: Vec<u32>,
}

impl Found {
    pub(super) fn instances(&self, thread: usize) -> u32 {
        thread.checked_sub(1).and_then(|i| self.threads.get(i)).copied().unwrap_or(1)
    }
}

#[derive(Clone, Copy)]
enum Entry<'a> {
    Named(&'a str),
    Closure(&'a LambdaDecl),
}

struct Walker<'a> {
    ck: &'a Checker<'a>,
    funcs: HashMap<&'a str, &'a FnDecl>,
    statics: &'a HashSet<&'a str>,
    /// the registered `match` statements; their arms are not part of the tree
    matches: &'a [MatchInfo],
    found: Found,
    pending: Vec<Entry<'a>>,
    /// (function, thread, threads running, locked) -> threads running afterwards
    seen: HashMap<(&'a str, usize, bool, bool), u32>,
    thread: usize,
    running: u32,
    locked: u32,
    loops: u32,
    locals: Vec<HashSet<&'a str>>,
}

pub(super) fn walk_program<'a>(ck: &'a Checker<'a>, prog: &'a Program, statics: &'a HashSet<&'a str>) -> Found {
    let matches: Vec<MatchInfo> = (0..).map_while(crate::sema_match::match_info).collect();
    walk_with(ck, prog, statics, &matches)
}

fn walk_with<'a>(ck: &'a Checker<'a>, prog: &'a Program, statics: &'a HashSet<&'a str>, matches: &'a [MatchInfo]) -> Found {
    let mut w = Walker {
        ck,
        funcs: prog.funcs.iter().map(|f| (f.name.as_str(), f)).collect(),
        statics,
        matches,
        found: Found::default(),
        pending: Vec::new(),
        seen: HashMap::default(),
        thread: MAIN,
        running: 0,
        locked: 0,
        loops: 0,
        locals: Vec::new(),
    };
    w.function("main");
    let mut next = 0;
    while let Some(entry) = w.pending.get(next).copied() {
        next += 1;
        (w.thread, w.running, w.locked, w.loops) = (next, 1, 0, 0);
        match entry {
            Entry::Named(n) => w.function(n),
            Entry::Closure(d) => w.body(&d.body, d.params.iter().map(|p| p.name.as_str()).collect()),
        }
    }
    w.found
}

impl<'a> Walker<'a> {
    fn function(&mut self, name: &str) {
        let Some(f) = self.funcs.get(name).copied() else { return };
        let key = (f.name.as_str(), self.thread, self.running > 0, self.locked > 0);
        if let Some(after) = self.seen.get(&key) {
            self.running = self.running.max(*after);
            return;
        }
        self.seen.insert(key, self.running);
        // The locks and loops of the caller do not reach into the names of the callee.
        let outer = std::mem::take(&mut self.locals);
        self.body(&f.body, f.params.iter().map(|p| p.name.as_str()).collect());
        self.locals = outer;
        self.seen.insert(key, self.running);
    }

    fn body(&mut self, b: &'a Block, params: HashSet<&'a str>) {
        self.locals.push(params);
        self.block(b);
        self.locals.pop();
    }

    fn block(&mut self, b: &'a Block) {
        let locked = self.locked;
        self.locals.push(HashSet::default());
        for s in &b.stmts {
            self.stmt(s);
        }
        self.locals.pop();
        self.locked = locked;
    }

    fn declare(&mut self, name: &'a str) {
        if let Some(scope) = self.locals.last_mut() {
            scope.insert(name);
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Let { name, init, .. } => {
                self.expr(init);
                self.declare(name);
                if self.takes_guard(init) {
                    self.locked += 1;
                }
            }
            Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
                self.expr(value);
                self.write(target);
            }
            Stmt::Step { target, .. } => self.write(target),
            Stmt::If { cond, then, els, .. } => {
                self.expr(cond);
                let before = self.running;
                self.block(then);
                let after = std::mem::replace(&mut self.running, before);
                if let Some(e) = els {
                    self.stmt(e);
                }
                self.running = self.running.max(after);
            }
            Stmt::While { cond, body, .. } => self.repeated(|w| {
                w.expr(cond);
                w.block(body);
            }),
            Stmt::For { name, start, end, body, .. } => {
                self.expr(start);
                self.expr(end);
                self.repeated(|w| {
                    w.locals.push(HashSet::default());
                    w.declare(name);
                    w.block(body);
                    w.locals.pop();
                });
            }
            Stmt::Return { value: Some(v), .. } => self.expr(v),
            Stmt::Defer(inner, ..) => self.stmt(inner),
            Stmt::Expr(e) => self.expr(e),
            Stmt::Block(b) => self.block(b),
            _ => {}
        }
    }

    fn repeated(&mut self, f: impl FnOnce(&mut Self)) {
        self.loops += 1;
        f(self);
        self.loops -= 1;
    }

    fn takes_guard(&self, init: &Expr) -> bool {
        let ExprKind::Call(name, args, _) = &init.kind else { return false };
        let Some(t) = self.target(name, args) else { return false };
        (t.starts_with("Mutex__") && t.ends_with("__lock"))
            || (t.starts_with("RwLock__") && (t.ends_with("__read") || t.ends_with("__write")))
    }

    fn target(&self, name: &str, args: &[Expr]) -> Option<String> {
        crate::impls::call_target(&self.ck.tcx, &self.ck.fns, &self.ck.expr_types, name, args)
    }

    /// The watched static that `name` means here.
    fn watched(&self, name: &str) -> Option<&'a str> {
        if self.locals.iter().any(|s| s.contains(name)) {
            return None;
        }
        self.statics.get(name).copied()
    }

    fn touch(&mut self, name: &str, write: bool, span: Span) {
        let Some(name) = self.watched(name) else { return };
        if self.locked > 0 {
            return;
        }
        let concurrent = self.thread != MAIN || self.running > 0;
        self.found.accesses.push(Access { name: name.to_string(), thread: self.thread, write, concurrent, span });
    }

    /// `place = ..`, `&place`: a write of the static at its root, or of the memory
    /// behind the pointer it holds.
    fn write(&mut self, place: &'a Expr) {
        match &place.kind {
            ExprKind::Ident(n) => self.touch(n, true, place.span),
            ExprKind::Field(b, ..) if !self.is_pointer(b) => self.write(b),
            ExprKind::Index(b, i) if !self.is_pointer(b) => {
                self.expr(i);
                self.write(b);
            }
            _ => {
                if let Some((name, span)) = self.pointer_root(place) {
                    self.touch(name, true, span);
                }
                self.expr(place)
            }
        }
    }

    /// The name a place behind a pointer is reached through: `*P`, `(*P).f`, `P[i]`.
    fn pointer_root(&self, place: &'a Expr) -> Option<(&'a str, Span)> {
        let (ExprKind::Unary(UnOp::Deref, base) | ExprKind::Field(base, ..) | ExprKind::Index(base, _)) = &place.kind else {
            return None;
        };
        match &base.kind {
            ExprKind::Ident(n) if self.is_pointer(base) => Some((n, base.span)),
            ExprKind::Cast(inner, _) => match &inner.kind {
                ExprKind::Ident(n) => Some((n, inner.span)),
                _ => None,
            },
            _ => self.pointer_root(base),
        }
    }

    fn is_pointer(&self, e: &Expr) -> bool {
        self.ck.expr_types.get(e.id as usize).is_some_and(Type::is_ptr)
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Ident(n) => self.ident(n, e.span),
            ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, place) => self.write(place),
            ExprKind::Lambda(d) => self.body(&d.body, d.params.iter().map(|p| p.name.as_str()).collect()),
            ExprKind::Call(name, args, _) => self.call(name, args),
            _ => {
                crate::ast::walk::children(e, &mut |k| self.expr(k));
            }
        }
    }

    fn ident(&mut self, name: &str, span: Span) {
        if self.watched(name).is_some() {
            self.touch(name, false, span);
        } else if self.funcs.contains_key(name) && !self.locals.iter().any(|s| s.contains(name)) {
            // a function used as a value may be called from here
            self.function(name);
        }
    }

    fn call(&mut self, name: &'a str, args: &'a [Expr]) {
        if let Some(info) = crate::sema_match::match_index_of(name).and_then(|i| self.matches.get(i)) {
            return self.match_arms(info);
        }
        let target = self.target(name, args).unwrap_or_else(|| name.to_string());
        if LOCK.contains(&target.as_str()) {
            self.locked += 1;
        } else if UNLOCK.contains(&target.as_str()) {
            self.locked = self.locked.saturating_sub(1);
        }
        if SYNC_PREFIXES.iter().any(|p| target.starts_with(p)) {
            for a in args.iter().filter(|a| !matches!(a.kind, ExprKind::Unary(UnOp::AddrOf, _) | ExprKind::Cast(..))) {
                self.expr(a);
            }
            return;
        }
        if self.thread_start(&target, args) {
            return;
        }
        self.receiver_and_arguments(name, &target, args);
        if target == "thread__scope" {
            self.run_scope(args);
        } else if JOINS.contains(&target.as_str()) || (target.starts_with("Thread__") && target.ends_with("__join")) {
            // a join in a loop collects every handle
            self.running = if self.loops > 0 { 0 } else { self.running.saturating_sub(1) };
        } else {
            self.function(&target);
        }
    }

    fn receiver_and_arguments(&mut self, name: &str, target: &str, args: &'a [Expr]) {
        let changes = crate::impls::method_name(name).is_some()
            && self.ck.fns.get(target).and_then(|s| s.params.first()).is_some_and(|p| matches!(p, Type::Ptr { mutable: true, .. }));
        for (i, a) in args.iter().enumerate() {
            match &a.kind {
                ExprKind::Lambda(_) if target == "thread__scope" => {}
                _ if i == 0 && changes => self.write(a),
                _ => self.expr(a),
            }
        }
    }

    /// `thread.scope` runs its body here and joins what the body started.
    fn run_scope(&mut self, args: &'a [Expr]) {
        let running = self.running;
        for a in args {
            if matches!(a.kind, ExprKind::Lambda(_)) {
                self.expr(a);
            }
        }
        self.running = running;
    }

    /// Records the threads this call starts. `true` = nothing else to follow.
    fn thread_start(&mut self, target: &str, args: &'a [Expr]) -> bool {
        if crate::thread_closure::is_sink(self.ck, target) {
            if let Some(entry) = args.last().and_then(|a| self.entry_of(a)) {
                self.spawn(entry, 1);
            }
            return true;
        }
        if target == "thread_start" || target == "thread_start_wasm" {
            args.iter().for_each(|a| self.expr(a));
            self.spawn(Entry::Named(THREAD_WORK), 1);
            return true;
        }
        if WORKER_APIS.contains(&target) {
            for a in args {
                match self.entry_of(a) {
                    Some(entry) => self.spawn(entry, 2),
                    None => self.expr(a),
                }
            }
            return true;
        }
        false
    }

    fn entry_of(&self, a: &'a Expr) -> Option<Entry<'a>> {
        match &a.kind {
            ExprKind::Lambda(d) => Some(Entry::Closure(d)),
            ExprKind::Ident(n) if self.funcs.contains_key(n.as_str()) => Some(Entry::Named(n)),
            _ => None,
        }
    }

    fn spawn(&mut self, entry: Entry<'a>, at_least: u32) {
        // Started in a loop or by a thread: more than one instance may run.
        let many = self.loops > 0 || self.thread != MAIN;
        let instances = if many { at_least.max(2) } else { at_least };
        // The same call site is walked once per caller state; it is one thread.
        let known = self.pending.iter().position(|e| same_entry(e, &entry) && many);
        if known.is_none() {
            self.pending.push(entry);
            self.found.threads.push(instances);
        }
        self.running = self.running.saturating_add(instances);
    }

    fn match_arms(&mut self, info: &'a MatchInfo) {
        self.expr(&info.subject);
        for arm in &info.arms {
            self.locals.push(HashSet::default());
            self.block(&arm.body);
            self.locals.pop();
        }
    }
}

fn same_entry(a: &Entry, b: &Entry) -> bool {
    match (a, b) {
        (Entry::Named(x), Entry::Named(y)) => x == y,
        (Entry::Closure(x), Entry::Closure(y)) => x.id == y.id,
        _ => false,
    }
}
