//! Walks every function in execution order and tracks which value looks into
//! which owner (rules B1, B2 and B5).

use super::invalidate::Effects;
use super::report;
use super::state::{Cause, State, Target};
use super::summary::{Frame, Summary};
use super::types::Types;
use super::views::captured_names;
use super::Finding;
use crate::ast::walk::children;
use crate::ast::{BinOp, Block, Expr, ExprId, ExprKind, FnDecl, LambdaDecl, Program, Stmt};
use crate::callgraph::CallGraph;
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::sema::Checker;
use crate::sema_match::{match_index_of, with_match};
use std::rc::Rc;

pub(super) struct Flow<'a> {
    pub ty: Types<'a>,
    pub consumed: &'a HashSet<ExprId>,
    pub effects: Effects<'a>,
    pub funcs: HashMap<&'a str, &'a FnDecl>,
    pub statics: HashSet<&'a str>,
    pub memo: HashMap<String, Rc<Summary>>,
    pub frame: Frame,
    pub out: &'a mut Vec<Finding>,
}

/// The path of a part of a value that is held by value, not behind a pointer.
fn value_path(e: &Expr, ty: &Types) -> Option<String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n.clone()),
        ExprKind::Field(b, f, _) if !matches!(ty.of(b), Some(crate::types::Type::Ptr { .. })) || ty.is_gc_handle(b) => {
            value_path(b, ty).map(|p| format!("{p}.{f}"))
        }
        _ => None,
    }
}

impl Flow<'_> {
    pub(super) fn report(&mut self, f: Finding) {
        self.out.push(f);
    }

    /// A thread that may outlive the function must not take a view along.
    fn sent_to_thread(&mut self, d: &LambdaDecl, at: Span, st: &State) {
        for name in crate::thread_closure::detached_captures(d.id) {
            if let Some(en) = st.within(&name).next() {
                let owner = self.owner_name(&en.origin.owner);
                self.out.push(report::sent_view(en, &owner, at));
            }
        }
    }

    /// `e` reads the value at `path`; `holds_view` says whether it may lead into foreign memory.
    fn use_of(&mut self, e: &Expr, path: &str, holds_view: bool, st: &mut State) {
        let stale = st.entries.iter().find(|en| {
            let part = super::path::covers(path, &en.name);
            let whole = holds_view && super::path::covers(&en.name, path);
            en.origin.dead.is_some() && (part || whole)
        });
        let Some(en) = stale.cloned() else { return };
        let Some((at, cause)) = en.origin.dead else { return };
        let noun = match self.ty.of(e) {
            Some(crate::types::Type::Ptr { reference: true, .. }) => "reference",
            Some(crate::types::Type::Ptr { .. }) => "raw pointer",
            Some(t) if !self.ty.holds_view(t) => "raw pointer",
            _ => "view",
        };
        let owner = self.owner_name(&en.origin.owner);
        self.report(report::stale_use(&en, &owner, e.span, at, cause, noun));
        // One message per stale value: what is derived from it adds nothing new.
        st.forget(&en.name);
    }

    fn consume(&mut self, e: &Expr, path: &str, st: &mut State) {
        if self.consumed.contains(&e.id) && !self.frame.deferred {
            let owner = self.owner_of(path, st);
            st.end(&owner, e.span, Cause::Moved, true);
        }
    }

    /// A name or a field of a by-value aggregate; false when `e` is something else.
    fn place_use(&mut self, e: &Expr, st: &mut State) -> bool {
        let Some(path) = value_path(e, &self.ty) else { return false };
        if path.starts_with(crate::foreach::HIDDEN) {
            return true;
        }
        let whole = matches!(e.kind, ExprKind::Ident(_));
        if self.ty.expr_holds_address(e) && !self.ty.is_length_read(e) {
            self.use_of(e, &path, whole || self.ty.expr_holds_view(e), st);
        }
        self.consume(e, &path, st);
        true
    }

    pub(super) fn expr(&mut self, e: &Expr, st: &mut State) {
        match &e.kind {
            ExprKind::Lambda(d) => {
                for name in captured_names(d) {
                    self.use_of(e, &name, true, st);
                }
                self.sent_to_thread(d, e.span, st);
                return self.closure_written(d, st);
            }
            ExprKind::Ident(_) | ExprKind::Field(..) if self.place_use(e, st) => return,
            ExprKind::Binary(BinOp::Eq | BinOp::Ne, a, b) => return self.compare(a, b, st),
            ExprKind::Call(name, ..) => {
                if let Some(idx) = match_index_of(name) {
                    return self.matched(idx, e, st);
                }
            }
            _ => {}
        }
        children(e, &mut |c| self.expr(c, st));
        if let ExprKind::Call(name, args, _) = &e.kind {
            // A call of a closure held in a local uses that local.
            if st.has_root(name) {
                self.use_of(e, name, true, st);
            }
            self.call(e, name, args, st);
            if !self.frame.deferred {
                self.closures_ran(name, args, st);
            }
        }
    }

    /// `rt.buf_ptr(&b) != old` asks whether the buffer moved; the stale address is not followed.
    fn compare(&mut self, a: &Expr, b: &Expr, st: &mut State) {
        for side in [a, b] {
            let stale_address = match &side.kind {
                ExprKind::Ident(n) => {
                    !self.ty.is_struct(side) && st.exact(n).any(|en| en.origin.target == Target::Buffer)
                }
                _ => false,
            };
            if !stale_address {
                self.expr(side, st);
            }
        }
    }

    fn matched(&mut self, idx: usize, e: &Expr, st: &mut State) {
        with_match(idx, |info| {
            self.expr(&info.subject, st);
            let subject = self.origins(&info.subject, st);
            let before = st.clone();
            let mut after: Option<State> = None;
            let mut value = Vec::new();
            for arm in &info.arms {
                let mut s = before.clone();
                let mut names = Vec::new();
                crate::moves::pattern_names(&arm.pat, &mut names);
                for n in &names {
                    s.forget(n);
                    subject.iter().for_each(|o| s.add(n, o.clone()));
                }
                let tail = match arm.body.stmts.last() {
                    Some(Stmt::Expr(t)) => Some(t),
                    _ => None,
                };
                if self.scoped(&arm.body, tail, &mut s) {
                    continue;
                }
                value = super::views::unite(value, self.take_tail(arm.span, &mut s));
                names.iter().for_each(|n| s.forget(n));
                match &mut after {
                    Some(a) => a.merge(s),
                    None => after = Some(s),
                }
            }
            self.frame.values.insert(e.id, value);
            *st = after.unwrap_or(before);
        });
    }

    /// The second round sees what the first one left behind; without a change it adds nothing.
    fn looped(&mut self, body: &Block, cond: Option<&Expr>, walked: Option<&Expr>, st: &mut State) {
        let before = st.clone();
        let mut breaks = State::default();
        for _ in 0..2 {
            let start = st.clone();
            if let Some(c) = cond {
                self.expr(c, st);
            }
            let outer_breaks = std::mem::take(&mut self.frame.breaks);
            let outer_continues = std::mem::take(&mut self.frame.continues);
            let outer_far = std::mem::take(&mut self.frame.far_jumps);
            let guard = walked.and_then(|seq| self.walk_guard(seq, st));
            let leaves = self.block(body, st);
            breaks.merge(std::mem::replace(&mut self.frame.breaks, outer_breaks));
            let continues = std::mem::replace(&mut self.frame.continues, outer_continues);
            let far = std::mem::replace(&mut self.frame.far_jumps, outer_far);
            self.frame.arrive(far);
            if leaves {
                *st = before.clone();
            }
            st.merge(continues);
            if let Some(name) = guard {
                self.check_walked(&name, st);
            }
            st.merge(before.clone());
            if *st == start {
                break;
            }
        }
        st.merge(breaks);
    }

    /// `for x in v` looks into the buffer of `v` until the loop ends.
    fn walk_guard(&mut self, seq: &Expr, st: &mut State) -> Option<String> {
        if !(self.ty.owns_buffer(seq) || self.ty.is_str(seq)) {
            return None;
        }
        let path = super::path::arg_path(seq)?;
        let name = format!("{}{}", crate::foreach::HIDDEN, path);
        st.forget(&name);
        for o in self.buffer_of(&path, seq.span, st) {
            st.add(&name, o);
        }
        Some(name)
    }

    fn check_walked(&mut self, name: &str, st: &mut State) {
        let stale = st.exact(name).find(|e| e.origin.dead.is_some()).cloned();
        if let Some(en) = stale {
            let Some((at, cause)) = en.origin.dead else { return };
            let owner = self.owner_name(&en.origin.owner);
            self.report(report::walked(&owner, en.origin.take, at, cause));
        }
        st.forget(name);
    }

    /// The sequence a desugared `for x in seq` reads its elements from.
    fn walked_by<'e>(body: &'e Block) -> Option<&'e Expr> {
        let Some(Stmt::Let { init, .. }) = body.stmts.first() else { return None };
        match &init.kind {
            ExprKind::Index(seq, i) => {
                let hidden = matches!(&i.kind, ExprKind::Ident(n) if n.starts_with(crate::foreach::HIDDEN));
                hidden.then_some(&**seq)
            }
            _ => None,
        }
    }

    /// Walks a block and ends its locals. True when control surely leaves it early.
    fn scoped(&mut self, b: &Block, tail: Option<&Expr>, st: &mut State) -> bool {
        let mut own: Vec<&str> = Vec::new();
        let mut leaves = false;
        let mark = self.frame.pending.len();
        for s in &b.stmts {
            if let Stmt::Let { name, .. } = s {
                own.push(name);
            }
            leaves |= self.stmt(s, st);
        }
        if !leaves {
            self.hold_tail(tail, st);
            self.run_deferred(st, mark);
        }
        self.frame.pending.truncate(mark);
        for name in own {
            self.expire(name, b.end, st);
        }
        leaves
    }

    pub(super) fn block(&mut self, b: &Block, st: &mut State) -> bool {
        self.scoped(b, None, st)
    }

    fn branch(&mut self, then: &Block, els: Option<&Stmt>, st: &mut State) -> bool {
        let mut a = st.clone();
        let then_leaves = self.block(then, &mut a);
        let else_leaves = els.is_some_and(|e| self.stmt(e, st));
        if else_leaves {
            *st = a;
        } else if !then_leaves {
            st.merge(a);
        }
        then_leaves && else_leaves
    }

    fn stmt(&mut self, s: &Stmt, st: &mut State) -> bool {
        match s {
            Stmt::Let { name, init, .. } => {
                self.expr(init, st);
                self.declare(name, init);
                self.bind(name, init, st);
                self.closure_bound(name, init);
            }
            Stmt::Assign { target, value, .. } => self.assign(target, value, st),
            Stmt::AssignOp { target, value, .. } => {
                self.expr(target, st);
                self.expr(value, st);
            }
            Stmt::Step { target, .. } => self.expr(target, st),
            Stmt::If { cond, then, els, .. } => {
                self.expr(cond, st);
                return self.branch(then, els.as_deref(), st);
            }
            Stmt::While { cond, body, .. } => self.looped(body, Some(cond), None, st),
            Stmt::For { start, end, body, .. } => {
                self.expr(start, st);
                self.expr(end, st);
                self.looped(body, None, Self::walked_by(body), st);
            }
            Stmt::Return { value, .. } => {
                match value {
                    Some(v) => {
                        self.expr(v, st);
                        self.returned(v, st);
                    }
                    None => self.leave(st, s.span()),
                }
                self.closure_exit(st);
                return true;
            }
            Stmt::Break(_, levels) => {
                self.frame.jump(*levels, false, st);
                return true;
            }
            Stmt::Continue(_, levels) => {
                self.frame.jump(*levels, true, st);
                return true;
            }
            Stmt::Defer(inner, _, _) => {
                let outer = std::mem::replace(&mut self.frame.deferred, true);
                self.stmt(inner, st);
                self.frame.deferred = outer;
                self.postpone(inner, st);
            }
            Stmt::Expr(e) => self.expr(e, st),
            Stmt::Block(b) => return self.block(b, st),
            Stmt::Error(_) => {}
        }
        false
    }
}

pub(super) fn check<'a>(ck: &'a Checker, prog: &'a Program, calls: &CallGraph, out: &'a mut Vec<Finding>) {
    let mut funcs: HashMap<&str, &FnDecl> = HashMap::default();
    for f in &prog.funcs {
        funcs.entry(f.name.as_str()).or_insert(f);
    }
    let drops = crate::moves::drop_types(&ck.tcx, &ck.fns);
    let ty = Types { ck, tcx: &ck.tcx, fns: &ck.fns, tys: &ck.expr_types, drops };
    let effects = Effects::new(prog, calls, &ty);
    let mut flow = Flow {
        ty,
        consumed: &ck.consumed,
        effects,
        funcs,
        statics: prog.statics.iter().map(|s| s.name.as_str()).collect(),
        memo: HashMap::default(),
        frame: Frame::default(),
        out,
    };
    for i in calls.order() {
        flow.summary(&prog.funcs[i].name);
    }
}
