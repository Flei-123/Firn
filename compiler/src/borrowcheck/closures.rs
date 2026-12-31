//! Closure bodies: checked where they are written, and run on the caller's views
//! wherever a closure that borrows its captures can be called.

use super::flow::Flow;
use super::state::State;
use crate::ast::{Expr, ExprKind, LambdaDecl};
use crate::capture::Mode;
use std::rc::Rc;

/// Does the closure write the caller's variables through its record? A closure
/// that leaves its function works on copies.
fn borrows(d: &LambdaDecl) -> bool {
    let info = crate::fnval::closure_info(d.id);
    info.is_some_and(|i| i.captures.iter().any(|c| matches!(c.mode, Mode::Borrow { .. })))
}

impl Flow<'_> {
    /// Walks the body in a frame of its own, with the captured names looking where
    /// they look in `st`. What it stores behind a parameter of the enclosing
    /// function is stored by that function too.
    fn closure_body(&mut self, d: &LambdaDecl, st: &mut State) {
        let outer = std::mem::take(&mut self.frame);
        self.frame.closures = outer.closures.clone();
        self.frame.params = outer.params.clone();
        self.frame.pointer = outer.pointer.clone();
        self.frame.exits = Some(State::default());
        for p in &d.params {
            st.forget(&p.name);
            self.frame.locals.insert(p.name.clone(), false);
        }
        self.block(&d.body, st);
        let inner = std::mem::replace(&mut self.frame, outer);
        st.merge(inner.exits.unwrap_or_default());
        for store in inner.found.stores {
            if !self.frame.found.stores.contains(&store) {
                self.frame.found.stores.push(store);
            }
        }
    }

    /// A `return` inside a closure body ends the call, not the enclosing function:
    /// what holds there holds for the caller too.
    pub(super) fn closure_exit(&mut self, st: &State) {
        if self.frame.exits.is_none() {
            return;
        }
        let mut after = st.clone();
        self.run_deferred(&mut after, 0);
        if let Some(exits) = &mut self.frame.exits {
            exits.merge(after);
        }
    }

    pub(super) fn closure_written(&mut self, d: &LambdaDecl, st: &State) {
        self.closure_body(d, &mut st.clone());
    }

    /// `let f = || ..` keeps the body around for the calls of `f`.
    pub(super) fn closure_bound(&mut self, name: &str, init: &Expr) {
        match &init.kind {
            ExprKind::Lambda(d) if borrows(d) => {
                self.frame.closures.insert(name.to_string(), Rc::new((**d).clone()));
            }
            _ => {
                self.frame.closures.remove(name);
            }
        }
    }

    /// After a call: the closure it called and those it was handed may have run.
    pub(super) fn closures_ran(&mut self, callee: &str, args: &[Expr], st: &mut State) {
        let mut ran: Vec<Rc<LambdaDecl>> = self.frame.closures.get(callee).cloned().into_iter().collect();
        for a in args {
            match &a.kind {
                ExprKind::Lambda(d) if borrows(d) => ran.push(Rc::new((**d).clone())),
                ExprKind::Ident(n) => ran.extend(self.frame.closures.get(n).cloned()),
                _ => {}
            }
        }
        for d in ran {
            // Only what the body does to the views counts here: its own findings
            // are reported where it is written.
            let reported = self.out.len();
            let mut inner = st.clone();
            self.closure_body(&d, &mut inner);
            self.out.drain(reported..);
            st.merge(inner);
        }
    }
}
