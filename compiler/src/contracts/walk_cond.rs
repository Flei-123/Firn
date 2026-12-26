// SPDX-License-Identifier: MPL-2.0
//! Boolean conditions: proving them from the facts and adding them as facts.

use crate::ast::{BinOp, Expr, ExprKind, UnOp};

use super::env::{Atoms, Env};
use super::linear::Lin;
use super::term::{Binding, Scope};
use super::text;

/// `l < r` as `lin <= 0` (`slack` 1) or `l <= r` (`slack` 0).
fn below(l: &Lin, r: &Lin, slack: i128) -> Option<Lin> {
    l.add_scaled(r, -1)?.add_scaled(&Lin::constant(slack), 1)
}

/// The comparison that holds when `op` does not.
fn negated(op: BinOp) -> BinOp {
    match op {
        BinOp::Eq => BinOp::Ne,
        BinOp::Ne => BinOp::Eq,
        BinOp::Lt => BinOp::Ge,
        BinOp::Le => BinOp::Gt,
        BinOp::Gt => BinOp::Le,
        _ => BinOp::Lt,
    }
}

/// The linear goals whose conjunction means `l op r` (not for `!=`).
fn goals(op: BinOp, l: &Lin, r: &Lin) -> Vec<Option<Lin>> {
    match op {
        BinOp::Eq => vec![below(l, r, 0), below(r, l, 0)],
        BinOp::Lt => vec![below(l, r, 1)],
        BinOp::Le => vec![below(l, r, 0)],
        BinOp::Gt => vec![below(r, l, 1)],
        BinOp::Ge => vec![below(r, l, 0)],
        _ => vec![None],
    }
}

pub(super) struct Cond<'s, 'i> {
    pub scope: &'s Scope<'i>,
    pub atoms: &'s mut Atoms,
}

impl Cond<'_, '_> {
    fn sides(&mut self, env: &Env, l: &Expr, r: &Expr, b: &Binding) -> Option<(Lin, Lin)> {
        Some((self.scope.term(env, self.atoms, l, b)?, self.scope.term(env, self.atoms, r, b)?))
    }

    /// A condition that is no arithmetic, identified by spelling and state.
    /// The callee's parameters are replaced first: its names mean nothing here.
    fn spelled(&self, env: &Env, e: &Expr, b: &Binding) -> String {
        let mut e = e.clone();
        substitute(&mut e, b);
        let e = &e;
        let mut key = format!("{}#{}", text::show(e), env.epoch);
        each_ident(e, &mut |n| key.push_str(&format!("@{}", env.version_of(n))));
        key
    }

    /// Is `e == want` on every path that reaches `env`?
    pub fn prove(&mut self, env: &Env, e: &Expr, want: bool, b: &Binding) -> bool {
        match &e.kind {
            ExprKind::Bool(v) => *v == want,
            ExprKind::Unary(UnOp::Not, a) => self.prove(env, a, !want, b),
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), l, r) => {
                // `a && b` true and `a || b` false need both sides.
                if (*op == BinOp::LAnd) == want {
                    self.prove(env, l, want, b) && self.prove(env, r, want, b)
                } else {
                    self.prove(env, l, want, b) || {
                        let mut rest = env.clone();
                        self.assume(&mut rest, l, !want, b);
                        self.prove(&rest, r, want, b)
                    }
                }
            }
            ExprKind::Binary(op, l, r) if op.is_cmp() => {
                let op = if want { *op } else { negated(*op) };
                let Some((l, r)) = self.sides(env, l, r, b) else {
                    return env.truths.contains(&(self.spelled(env, e, b), want));
                };
                if op == BinOp::Ne {
                    return [below(&l, &r, 1), below(&r, &l, 1)].into_iter().flatten().any(|g| self.atoms.entails(env, &g));
                }
                goals(op, &l, &r).into_iter().all(|g| g.is_some_and(|g| self.atoms.entails(env, &g)))
            }
            _ => env.truths.contains(&(self.spelled(env, e, b), want)),
        }
    }

    pub fn assume(&mut self, env: &mut Env, e: &Expr, want: bool, b: &Binding) {
        match &e.kind {
            ExprKind::Unary(UnOp::Not, a) => self.assume(env, a, !want, b),
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), l, r) => {
                if (*op == BinOp::LAnd) == want {
                    self.assume(env, l, want, b);
                    self.assume(env, r, want, b);
                }
            }
            ExprKind::Binary(op, l, r) if op.is_cmp() => {
                let op = if want { *op } else { negated(*op) };
                match self.sides(env, l, r, b) {
                    Some((l, r)) => self.compare(env, op, &l, &r),
                    None => {
                        let key = self.spelled(env, e, b);
                        env.truths.push((key, want));
                    }
                }
            }
            _ => {
                let key = self.spelled(env, e, b);
                env.truths.push((key, want));
            }
        }
    }

    pub fn compare(&mut self, env: &mut Env, op: BinOp, l: &Lin, r: &Lin) {
        if op != BinOp::Ne {
            env.facts.extend(goals(op, l, r).into_iter().flatten());
            return;
        }
        // `!=` is only usable once one order is already excluded.
        if below(r, l, 0).is_some_and(|g| self.atoms.entails(env, &g)) {
            env.facts.extend(below(r, l, 1));
        } else if below(l, r, 0).is_some_and(|g| self.atoms.entails(env, &g)) {
            env.facts.extend(below(l, r, 1));
        }
    }

    /// What is known about the values of a condition, for a message.
    pub fn known(&mut self, env: &Env, e: &Expr, b: &Binding) -> String {
        let mut values = Vec::new();
        self.values(env, e, b, &mut values);
        let mut constants = Vec::new();
        each_ident(e, &mut |n| {
            if let Some(v) = b.args.get(n).and_then(|a| match a.kind {
                ExprKind::Int(v) => Some(v),
                _ => None,
            }) {
                constants.push(format!("{n} = {v}"));
            }
        });
        let facts = self.atoms.describe(env, &values);
        match (constants.is_empty(), facts.as_str()) {
            (true, _) => facts,
            (false, "nothing") => constants.join(", "),
            (false, _) => format!("{}, {facts}", constants.join(", ")),
        }
    }

    fn values(&mut self, env: &Env, e: &Expr, b: &Binding, out: &mut Vec<Lin>) {
        match &e.kind {
            ExprKind::Binary(op, l, r) if op.is_cmp() => {
                out.extend(self.scope.term(env, self.atoms, l, b));
                out.extend(self.scope.term(env, self.atoms, r, b));
            }
            _ => crate::ast::walk::children(e, &mut |c| self.values(env, c, b, out)),
        }
    }
}

fn substitute(e: &mut Expr, b: &Binding) {
    if let ExprKind::Ident(n) = &e.kind {
        if let Some(arg) = b.args.get(n) {
            *e = super::desugar::strip_deref(arg).clone();
            return;
        }
    }
    crate::ast::walk::children_mut(e, &mut |c| substitute(c, b));
}

fn each_ident(e: &Expr, f: &mut dyn FnMut(&str)) {
    if let ExprKind::Ident(n) = &e.kind {
        f(n);
    }
    crate::ast::walk::children(e, &mut |c| each_ident(c, f));
}
