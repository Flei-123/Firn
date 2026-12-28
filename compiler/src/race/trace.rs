// SPDX-License-Identifier: MPL-2.0
//! Reads the steps of a function off its checked syntax tree.

use super::steps::{Entry, Step};
use crate::ast::{Block, Expr, ExprKind, FnDecl, LambdaDecl, Stmt, UnOp};
use crate::diag::Span;
use crate::fx::HashSet;
use crate::sema::Checker;
use crate::sema_match::MatchInfo;
use crate::types::Type;

/// The function the runtime runs on a thread of `thread_start`.
pub(super) const THREAD_WORK: &str = "__thread_work";
const LOCK: &[&str] = &["thread_lock", "__thread_lock", "__thread_lock_raw"];
const UNLOCK: &[&str] = &["thread_unlock", "__thread_unlock", "__thread_unlock_raw"];
/// Calls whose address arguments are synchronisation words, not data.
const SYNC_PREFIXES: &[&str] = &["__atomic_", "__thread_futex", "thread_lock", "thread_unlock"];
/// Calls that run a function value they are given on another thread.
const WORKER_APIS: &[&str] = &["pool__submit", "pool__run_all", "jobs__spawn", "jobs__parallel_for", "jobs__parallel_each", "jobs__group_go"];
const JOINS: &[&str] = &["thread_wait", "thread__Task__join", "pool__wait_idle", "pool__shutdown"];

/// What a tracer has to know about the program.
pub(super) struct Program<'a> {
    pub ck: &'a Checker<'a>,
    pub functions: HashSet<&'a str>,
    pub statics: &'a HashSet<&'a str>,
    /// the registered `match` statements; their arms are not part of the tree
    pub matches: Vec<MatchInfo>,
}

struct Tracer<'a> {
    program: &'a Program<'a>,
    locals: Vec<HashSet<&'a str>>,
    out: Vec<Step>,
}

pub(super) fn trace<'a>(program: &'a Program<'a>, f: &'a FnDecl) -> Vec<Step> {
    let mut t = Tracer { program, locals: Vec::new(), out: Vec::new() };
    t.body(&f.body, f.params.iter().map(|p| p.name.as_str()).collect());
    t.out
}

impl<'a> Tracer<'a> {
    /// The steps `f` adds.
    fn part(&mut self, f: impl FnOnce(&mut Self)) -> Vec<Step> {
        let outer = std::mem::take(&mut self.out);
        f(self);
        std::mem::replace(&mut self.out, outer)
    }

    fn body(&mut self, b: &'a Block, params: HashSet<&'a str>) {
        self.locals.push(params);
        self.block(b);
        self.locals.pop();
    }

    fn lambda(&mut self, d: &'a LambdaDecl) {
        self.body(&d.body, d.params.iter().map(|p| p.name.as_str()).collect());
    }

    fn block(&mut self, b: &'a Block) {
        self.locals.push(HashSet::default());
        let steps = self.part(|t| b.stmts.iter().for_each(|s| t.stmt(s)));
        self.locals.pop();
        self.out.push(Step::Block(steps));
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
                    self.out.push(Step::Lock);
                }
            }
            Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
                self.expr(value);
                self.write(target);
            }
            Stmt::Step { target, .. } => self.write(target),
            Stmt::If { cond, then, els, .. } => {
                self.expr(cond);
                let then = self.part(|t| t.block(then));
                let els = self.part(|t| els.iter().for_each(|e| t.stmt(e)));
                self.out.push(Step::Either(then, els));
            }
            Stmt::While { cond, body, .. } => self.repeated(|t| {
                t.expr(cond);
                t.block(body);
            }),
            Stmt::For { name, start, end, body, .. } => {
                self.expr(start);
                self.expr(end);
                self.repeated(|t| {
                    t.locals.push(HashSet::default());
                    t.declare(name);
                    t.block(body);
                    t.locals.pop();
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
        let steps = self.part(f);
        self.out.push(Step::Loop(steps));
    }

    fn takes_guard(&self, init: &Expr) -> bool {
        let ExprKind::Call(name, args, _) = &init.kind else { return false };
        let Some(t) = self.target(name, args) else { return false };
        (t.starts_with("Mutex__") && t.ends_with("__lock"))
            || (t.starts_with("RwLock__") && (t.ends_with("__read") || t.ends_with("__write")))
    }

    fn target(&self, name: &str, args: &[Expr]) -> Option<String> {
        let ck = self.program.ck;
        crate::impls::call_target(&ck.tcx, &ck.fns, &ck.expr_types, name, args)
    }

    fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|s| s.contains(name))
    }

    /// `name` counts if it is a watched static here. A second access behind the first one changes
    /// nothing, as long as no lock, call or thread is between them.
    fn touch(&mut self, name: &str, write: bool, span: Span) -> bool {
        if !self.program.statics.contains(name) || self.is_local(name) {
            return false;
        }
        let same = |s: &Step| matches!(s, Step::Touch { name: n, write: w, .. } if n == name && *w == write);
        let is_known = self.out.iter().rev().take_while(|s| matches!(s, Step::Touch { .. })).any(same);
        if !is_known {
            self.out.push(Step::Touch { name: name.to_string(), write, span });
        }
        true
    }

    /// `place = ..`, `&place`: a write of the static at its root, or of the memory
    /// behind the pointer it holds.
    fn write(&mut self, place: &'a Expr) {
        match &place.kind {
            ExprKind::Ident(n) => {
                self.touch(n, true, place.span);
            }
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
        self.program.ck.expr_types.get(e.id as usize).is_some_and(Type::is_ptr)
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Ident(n) => {
                // a function used as a value may be called from here
                if !self.touch(n, false, e.span) && self.program.functions.contains(n.as_str()) && !self.is_local(n) {
                    self.out.push(Step::Call(n.clone()));
                }
            }
            ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, place) => self.write(place),
            ExprKind::Lambda(d) => self.lambda(d),
            ExprKind::Call(name, args, _) => self.call(name, args),
            _ => {
                crate::ast::walk::children(e, &mut |k| self.expr(k));
            }
        }
    }

    fn call(&mut self, name: &'a str, args: &'a [Expr]) {
        let program = self.program;
        if let Some(info) = crate::sema_match::match_index_of(name).and_then(|i| program.matches.get(i)) {
            self.expr(&info.subject);
            info.arms.iter().for_each(|arm| self.block(&arm.body));
            return;
        }
        let target = self.target(name, args).unwrap_or_else(|| name.to_string());
        if LOCK.contains(&target.as_str()) {
            self.out.push(Step::Lock);
        } else if UNLOCK.contains(&target.as_str()) {
            self.out.push(Step::Unlock);
        }
        if SYNC_PREFIXES.iter().any(|p| target.starts_with(p)) {
            for a in args.iter().filter(|a| !matches!(a.kind, ExprKind::Unary(UnOp::AddrOf, _) | ExprKind::Cast(..))) {
                self.expr(a);
            }
            return;
        }
        if self.starts_threads(&target, args) {
            return;
        }
        self.receiver_and_arguments(name, &target, args);
        if target == "thread__scope" {
            let steps = self.part(|t| args.iter().filter_map(lambda_of).for_each(|d| t.lambda(d)));
            self.out.push(Step::Scope(steps));
        } else if JOINS.contains(&target.as_str()) || (target.starts_with("Thread__") && target.ends_with("__join")) {
            self.out.push(Step::Join);
        } else if program.functions.contains(target.as_str()) {
            self.out.push(Step::Call(target));
        }
    }

    fn receiver_and_arguments(&mut self, name: &str, target: &str, args: &'a [Expr]) {
        let changes = crate::impls::method_name(name).is_some()
            && self.program.ck.fns.get(target).and_then(|s| s.params.first()).is_some_and(|p| matches!(p, Type::Ptr { mutable: true, .. }));
        for (i, a) in args.iter().enumerate() {
            match &a.kind {
                ExprKind::Lambda(_) if target == "thread__scope" => {}
                _ if i == 0 && changes => self.write(a),
                _ => self.expr(a),
            }
        }
    }

    /// Adds the threads this call starts. `true` = nothing else to look at.
    fn starts_threads(&mut self, target: &str, args: &'a [Expr]) -> bool {
        if crate::thread_closure::is_sink(self.program.ck, target) {
            if let Some(entry) = args.last().and_then(|a| self.entry_of(a)) {
                self.out.push(Step::Start { entry, at_least: 1 });
            }
            return true;
        }
        if target == "thread_start" || target == "thread_start_wasm" {
            args.iter().for_each(|a| self.expr(a));
            self.out.push(Step::Start { entry: Entry::Function(THREAD_WORK.to_string()), at_least: 1 });
            return true;
        }
        if WORKER_APIS.contains(&target) {
            for a in args {
                match self.entry_of(a) {
                    Some(entry) => self.out.push(Step::Start { entry, at_least: 2 }),
                    None => self.expr(a),
                }
            }
            return true;
        }
        false
    }

    fn entry_of(&mut self, a: &'a Expr) -> Option<Entry> {
        match &a.kind {
            ExprKind::Lambda(d) => Some(Entry::Closure(self.part(|t| t.lambda(d)))),
            ExprKind::Ident(n) if self.program.functions.contains(n.as_str()) => Some(Entry::Function(n.clone())),
            _ => None,
        }
    }
}

fn lambda_of(e: &Expr) -> Option<&LambdaDecl> {
    match &e.kind {
        ExprKind::Lambda(d) => Some(d),
        _ => None,
    }
}
