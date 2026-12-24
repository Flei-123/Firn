//! Where values end: the end of a block, `defer`, `return` and the end of a
//! function. A view must not reach a place that lives longer than its owner.

use super::flow::Flow;
use super::path::{covers, root_of};
use super::report;
use super::state::{Cause, State, Target};
use super::summary::parameter_of;
use super::views::unite;
use crate::ast::walk::children;
use crate::ast::{Expr, ExprKind, Stmt};
use crate::diag::Span;
use crate::refparam::walk_exprs;

/// Holds the value of a block while its locals end.
const TAIL: &str = "__tail";

impl Flow<'_> {
    /// Remembers what a `defer` will free when its block is left.
    pub(super) fn postpone(&mut self, inner: &Stmt, st: &State) {
        let mut calls: Vec<Expr> = Vec::new();
        let mut note = |e: &Expr| {
            if matches!(e.kind, ExprKind::Call(..)) {
                calls.push(e.clone());
            }
        };
        match inner {
            Stmt::Expr(e) => visit(e, &mut note),
            Stmt::Block(b) => walk_exprs(b, &mut note),
            _ => {}
        }
        for call in calls {
            let ExprKind::Call(name, args, _) = &call.kind else { continue };
            for (path, cause) in self.ends_of(name, args, st) {
                self.frame.pending.push((path, cause, call.span));
            }
        }
    }

    pub(super) fn run_deferred(&self, st: &mut State, from: usize) {
        for (path, cause, at) in self.frame.pending[from..].iter().rev() {
            st.end(path, *at, *cause, *cause == Cause::Moved);
        }
    }

    /// The local `name` goes out of scope: references to it end, and its
    /// buffer too when a `drop` frees it.
    pub(super) fn expire(&mut self, name: &str, at: Span, st: &mut State) {
        let dropped = self.frame.locals.get(name).copied().unwrap_or(false);
        for en in &mut st.entries {
            let ends = match en.origin.target {
                Target::Place => true,
                Target::Buffer => dropped,
                _ => false,
            };
            if ends && covers(name, &en.origin.owner) {
                en.origin.dead = en.origin.dead.or(Some((at, Cause::Left)));
            }
        }
        st.forget(name);
    }

    /// The value of a block leaves it: it must survive the block's locals.
    pub(super) fn hold_tail(&mut self, tail: Option<&Expr>, st: &mut State) {
        let Some(e) = tail else { return };
        for o in self.origins(e, st) {
            st.add(TAIL, o);
        }
    }

    pub(super) fn take_tail(&mut self, span: Span, st: &mut State) -> Vec<super::state::Origin> {
        let found: Vec<_> = st.exact(TAIL).cloned().collect();
        st.forget(TAIL);
        for en in &found {
            if let Some((at, cause)) = en.origin.dead {
                self.report(report::value_outlives(&self.owner_name(&en.origin.owner), span, at, cause));
            }
        }
        found.into_iter().map(|e| e.origin).collect()
    }

    pub(super) fn owner_name(&self, owner: &str) -> String {
        report::display(&self.name_of_owner(owner))
    }

    fn is_outside(&self, owner: &str) -> bool {
        owner.starts_with('#') || self.statics.contains(root_of(owner))
    }

    /// Does the buffer of a local end when the function returns?
    fn ends_here(&self, owner: &str, target: Target) -> bool {
        target == Target::Buffer && self.frame.locals.get(root_of(owner)).copied().unwrap_or(false)
    }

    pub(super) fn returned(&mut self, value: &Expr, st: &State) {
        let found = self.origins(value, st);
        let mut after = st.clone();
        self.run_deferred(&mut after, 0);
        for o in found {
            if self.is_outside(&o.owner) {
                self.frame.found.result = unite(std::mem::take(&mut self.frame.found.result), vec![o]);
                continue;
            }
            let freed = self.frame.pending.iter().find(|(path, _, _)| covers(path, &o.owner));
            let name = self.owner_name(&o.owner);
            match freed {
                Some((_, cause, at)) if o.target == Target::Buffer => {
                    self.report(report::value_outlives(&name, value.span, *at, *cause));
                }
                _ if self.ends_here(&o.owner, o.target) => {
                    self.report(report::value_outlives(&name, value.span, value.span, Cause::Left));
                }
                _ => {}
            }
        }
        self.leave(&after, value.span);
    }

    /// At a way out of the function: what is stored behind a pointer parameter
    /// or in a `static` stays visible to the rest of the program.
    /// Only a place that can hold a view safe code reads is part of the summary:
    /// raw pointers and addresses in integers are answered for with `unsafe`.
    /// Following them too multiplies without end in pointer-rich programs.
    fn caller_sees(&self, param: usize, below: &str) -> bool {
        let Some(Some(pointee)) = self.frame.pointees.get(param) else { return true };
        self.ty.keeps_view_at(pointee, below)
    }

    pub(super) fn leave(&mut self, st: &State, span: Span) {
        let mut after = st.clone();
        self.run_deferred(&mut after, 0);
        for en in &after.entries {
            let root = root_of(&en.name);
            let param = self.frame.params.iter().position(|p| p == root);
            let lasting = self.statics.contains(root) || param.is_some_and(|i| self.frame.pointer[i]);
            let seed = en.name == root && en.origin.target == Target::Value;
            if !lasting || seed {
                continue;
            }
            let name = report::display(&en.name);
            if let Some((at, cause)) = en.origin.dead {
                self.report(report::stored_outlives(&name, &self.owner_name(&en.origin.owner), span, at, cause));
            } else if self.ends_here(&en.origin.owner, en.origin.target) {
                let owner = self.owner_name(&en.origin.owner);
                self.report(report::stored_outlives(&name, &owner, span, span, Cause::Left));
            } else if let Some(i) = param.filter(|_| self.is_outside(&en.origin.owner)) {
                // An object that points into itself is its own business.
                if parameter_of(&en.origin.owner).is_some_and(|(n, _)| n == i) {
                    continue;
                }
                if !self.caller_sees(i, &en.name[root.len()..]) {
                    continue;
                }
                let store = (format!("#{i}{}", &en.name[root.len()..]), en.origin.clone());
                if !self.frame.found.stores.contains(&store) {
                    self.frame.found.stores.push(store);
                }
            }
        }
    }
}

fn visit(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    children(e, &mut |c| visit(c, f));
}
