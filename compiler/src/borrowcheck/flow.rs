//! Walks every function in execution order and tracks which local holds a
//! pointer or view into which place (rules B1, B2 and B5).

use super::invalidate::Effects;
use super::path::{place_path, place_root};
use super::report;
use super::state::{Cause, Entry, State, Target};
use super::views::{origin, Types};
use super::Finding;
use crate::ast::walk::children;
use crate::ast::{BinOp, Block, Expr, ExprId, ExprKind, LambdaDecl, Program, Stmt, UnOp};
use crate::diag::Span;
use crate::fx::HashSet;
use crate::sema::Checker;
use crate::sema_match::{match_index_of, with_match};

struct Flow<'a> {
    ty: Types<'a>,
    consumed: &'a HashSet<ExprId>,
    effects: Effects<'a>,
    /// What holds where `break` or `continue` leaves the innermost loop body.
    exits: State,
    /// Inside `defer`: the statement runs at the end of the block, so what it
    /// frees is still alive for everything that follows here.
    deferred: bool,
    out: &'a mut Vec<Finding>,
}

fn root_of(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}

impl Flow<'_> {
    fn use_of(&mut self, e: &Expr, name: &str, st: &mut State) {
        let Some(en) = st.find(name) else { return };
        let Some((at, cause)) = en.origin.dead else { return };
        self.out.push(report::stale_use(en, e.span, at, cause, self.ty.is_struct(e)));
        // One message per stale value: what is derived from it adds nothing new.
        st.forget(name);
    }

    /// A thread that may outlive the function must not take a view along.
    fn sent_to_thread(&mut self, d: &LambdaDecl, at: Span, st: &State) {
        for name in crate::thread_closure::detached_captures(d.id) {
            if let Some(en) = st.find(&name) {
                self.out.push(report::sent_view(en, at));
            }
        }
    }

    fn lend(&mut self, args: &[Expr], st: &mut State) {
        let mut lent: Vec<(&str, Span)> = Vec::new();
        for a in args {
            if let ExprKind::Unary(UnOp::InoutOf, inner) = &a.kind {
                lent.extend(place_root(inner).map(|(root, _)| (root, a.span)));
            }
        }
        for a in args {
            let ExprKind::Ident(q) = &a.kind else { continue };
            let Some(en) = st.find(q) else { continue };
            if let Some((_, sp)) = lent.iter().find(|(r, _)| *r == root_of(&en.origin.owner)) {
                self.out.push(report::pointer_beside_inout(en, a.span, *sp));
            }
        }
        if self.deferred {
            return;
        }
        for (root, sp) in lent {
            for en in st.entries.iter_mut().filter(|e| root_of(&e.origin.owner) == root) {
                en.origin.dead = en.origin.dead.or(Some((sp, Cause::Inout)));
            }
        }
    }

    fn call(&mut self, e: &Expr, name: &str, args: &[Expr], st: &mut State) {
        if st.entries.is_empty() {
            return;
        }
        self.lend(args, st);
        if self.deferred || !st.tracks_buffers() {
            return;
        }
        for (path, cause) in self.effects.of_call(name, args, &self.ty) {
            let path = self.behind_pointer(path, st);
            st.end_buffers(&path, e.span, cause);
        }
    }

    /// `let p = &b; rt.buf_free(p)` frees the buffer of `b`.
    fn behind_pointer(&self, path: String, st: &State) -> String {
        let root = root_of(&path);
        match st.find(root) {
            Some(en) if en.origin.target == Target::Place => format!("{}{}", en.origin.owner, &path[root.len()..]),
            _ => path,
        }
    }

    fn matched(&mut self, idx: usize, st: &mut State) {
        with_match(idx, |info| {
            self.expr(&info.subject, st);
            let before = st.clone();
            let mut after: Option<State> = None;
            for arm in &info.arms {
                let mut s = before.clone();
                if self.block(&arm.body, &mut s) {
                    continue;
                }
                match &mut after {
                    Some(a) => a.merge(s),
                    None => after = Some(s),
                }
            }
            *st = after.unwrap_or(before);
        });
    }

    fn expr(&mut self, e: &Expr, st: &mut State) {
        match &e.kind {
            ExprKind::Lambda(d) => return self.sent_to_thread(d, e.span, st),
            ExprKind::Ident(n) => {
                self.use_of(e, n, st);
                if self.consumed.contains(&e.id) && !self.deferred {
                    st.end_buffers(n, e.span, Cause::Moved);
                }
                return;
            }
            ExprKind::Binary(BinOp::Eq | BinOp::Ne, a, b) => return self.compare(a, b, st),
            ExprKind::Call(name, ..) => {
                if let Some(idx) = match_index_of(name) {
                    return self.matched(idx, st);
                }
            }
            _ if self.ty.is_length_read(e) => {
                if let ExprKind::Field(b, ..) = &e.kind {
                    if matches!(b.kind, ExprKind::Ident(_)) {
                        return;
                    }
                }
            }
            _ => {}
        }
        let mut kids: Vec<&Expr> = Vec::new();
        children(e, &mut |c| kids.push(c));
        for c in kids {
            self.expr(c, st);
        }
        if let ExprKind::Call(name, args, _) = &e.kind {
            self.call(e, name, args, st);
        }
    }

    /// `rt.buf_ptr(&b) != old` asks whether the buffer moved; the stale address is not followed.
    fn compare(&mut self, a: &Expr, b: &Expr, st: &mut State) {
        for side in [a, b] {
            let stale_address = match &side.kind {
                ExprKind::Ident(n) => {
                    !self.ty.is_struct(side) && st.find(n).is_some_and(|en| en.origin.target == Target::Buffer)
                }
                _ => false,
            };
            if !stale_address {
                self.expr(side, st);
            }
        }
    }

    fn bind(&mut self, name: &str, value: &Expr, st: &mut State) {
        let found = origin(value, &self.ty, st);
        st.forget(name);
        st.owner_replaced(name);
        if let Some(origin) = found {
            st.entries.push(Entry { name: name.to_string(), origin });
        }
    }

    /// The second round sees what the first one left behind; without a change it adds nothing.
    fn looped(&mut self, body: &Block, cond: Option<&Expr>, st: &mut State) {
        let before = st.clone();
        for _ in 0..2 {
            let start = st.clone();
            if let Some(c) = cond {
                self.expr(c, st);
            }
            let outer = std::mem::take(&mut self.exits);
            let leaves = self.block(body, st);
            let exits = std::mem::replace(&mut self.exits, outer);
            if leaves {
                *st = before.clone();
            }
            st.merge(exits);
            st.merge(before.clone());
            if *st == start {
                break;
            }
        }
    }

    /// Returns true when control surely leaves the block early.
    fn block(&mut self, b: &Block, st: &mut State) -> bool {
        let mut own: Vec<&str> = Vec::new();
        let mut leaves = false;
        for s in &b.stmts {
            if let Stmt::Let { name, .. } = s {
                own.push(name);
            }
            leaves |= self.stmt(s, st);
        }
        for name in own {
            st.forget(name);
        }
        leaves
    }

    fn assign(&mut self, target: &Expr, value: &Expr, st: &mut State) {
        self.expr(value, st);
        if let ExprKind::Ident(n) = &target.kind {
            return self.bind(n, value, st);
        }
        self.expr(target, st);
        if let Some(path) = place_path(target) {
            st.owner_replaced(&path);
        }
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
                self.bind(name, init, st);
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
            Stmt::While { cond, body, .. } => self.looped(body, Some(cond), st),
            Stmt::For { start, end, body, .. } => {
                self.expr(start, st);
                self.expr(end, st);
                self.looped(body, None, st);
            }
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    self.expr(v, st);
                }
                return true;
            }
            Stmt::Break(_) | Stmt::Continue(_) => {
                self.exits.merge(st.clone());
                return true;
            }
            Stmt::Defer(inner, _, _) => {
                let outer = std::mem::replace(&mut self.deferred, true);
                self.stmt(inner, st);
                self.deferred = outer;
            }
            Stmt::Expr(e) => self.expr(e, st),
            Stmt::Block(b) => return self.block(b, st),
            Stmt::Error(_) => {}
        }
        false
    }
}

pub(super) fn check(ck: &Checker, prog: &Program, out: &mut Vec<Finding>) {
    let mut flow = Flow {
        ty: Types { tcx: &ck.tcx, fns: &ck.fns, tys: &ck.expr_types },
        consumed: &ck.consumed,
        effects: Effects::new(prog),
        exits: State::default(),
        deferred: false,
        out,
    };
    for func in &prog.funcs {
        if !crate::escape::has_allow_escape(func) {
            flow.block(&func.body, &mut State::default());
        }
    }
}
