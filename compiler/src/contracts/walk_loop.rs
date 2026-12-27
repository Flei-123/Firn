// SPDX-License-Identifier: MPL-2.0
//! Loops. Everything the body writes gets a new name before the body is
//! walked, so what holds there holds in every round. The one thing that is
//! carried over: a variable the body only ever raises (or only lowers) stays
//! above (below) its value at entry.

use crate::ast::{BinOp, Block, Expr, ExprKind, Stmt};
use crate::fx::{HashMap, HashSet};

use super::env::Env;
use super::linear::Lin;
use super::term::Binding;
use super::walk::{each_expr, root_name, stmt_parts, Part, Walker};

#[derive(Clone, Copy, PartialEq)]
enum Trend {
    Up,
    Down,
    Any,
}

/// What a loop body may change.
#[derive(Default)]
struct Writes {
    names: HashMap<String, Trend>,
    breaks: bool,
}

impl Writes {
    fn note(&mut self, target: &Expr, trend: Trend) {
        let trend = match &target.kind {
            ExprKind::Ident(_) => trend,
            _ => Trend::Any,
        };
        if let Some(n) = root_name(target) {
            let e = self.names.entry(n).or_insert(trend);
            if *e != trend {
                *e = Trend::Any;
            }
        }
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Assign { target, value, .. } => self.note(target, assign_trend(target, value)),
            Stmt::AssignOp { target, op, value, .. } => self.note(target, op_trend(*op, value)),
            Stmt::Step { target, up, .. } => self.note(target, if *up { Trend::Up } else { Trend::Down }),
            Stmt::Break(..) => self.breaks = true,
            _ => {}
        }
        stmt_parts(s, &mut |part| {
            if let Part::Block(b) = part {
                self.block(b);
            }
        });
        // Assignments hiding in an `else if` chain or a `defer`.
        match s {
            Stmt::If { els: Some(e), .. } => self.stmt(e),
            Stmt::Defer(inner, ..) => self.stmt(inner),
            _ => {}
        }
    }
}

fn positive_literal(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Int(n) if n >= 0)
}

fn op_trend(op: BinOp, value: &Expr) -> Trend {
    match op {
        BinOp::Add if positive_literal(value) => Trend::Up,
        BinOp::Sub if positive_literal(value) => Trend::Down,
        _ => Trend::Any,
    }
}

/// `x = x + k` counts like `x += k`.
fn assign_trend(target: &Expr, value: &Expr) -> Trend {
    let (ExprKind::Ident(t), ExprKind::Binary(op, l, r)) = (&target.kind, &value.kind) else { return Trend::Any };
    match &l.kind {
        ExprKind::Ident(n) if n == t => op_trend(*op, r),
        _ => Trend::Any,
    }
}

impl Walker<'_> {
    /// Gives everything the body writes a new name; returns whether it may
    /// leave early through `break`.
    fn enter_loop(&mut self, env: &mut Env, body: &Block, cond: Option<&Expr>) -> bool {
        let mut w = Writes::default();
        w.block(body);
        let mut before: Vec<(String, Trend, Option<Lin>)> = Vec::new();
        let mut at: HashMap<String, Expr> = HashMap::default();
        each_expr(body, &mut |e| {
            if let ExprKind::Ident(n) = &e.kind {
                if w.names.contains_key(n) {
                    at.entry(n.clone()).or_insert_with(|| e.clone());
                }
            }
        });
        let mut names: Vec<&String> = w.names.keys().collect();
        names.sort();
        for n in names {
            let old = at.get(n).and_then(|e| self.scope.term(env, &mut self.atoms, e, &Binding::default()));
            before.push((n.clone(), w.names[n], old));
        }
        let writes_static = w.names.keys().any(|n| !self.scope.locals.contains(n));
        if writes_static || self.has_effects(body) || cond.is_some_and(|c| self.expr_has_effects(c)) {
            env.memory_written(&mut self.atoms);
        }
        for (name, trend, old) in before {
            env.assigned(&name, &mut self.atoms);
            let (Some(old), Some(place)) = (old, at.get(&name)) else { continue };
            // Holds because the arithmetic traps instead of wrapping.
            if trend == Trend::Any || self.scope.unchecked || self.scope.aliased.contains(&name) {
                continue;
            }
            if let Some(new) = self.scope.term(env, &mut self.atoms, place, &Binding::default()) {
                let op = if trend == Trend::Up { BinOp::Ge } else { BinOp::Le };
                self.cond().compare(env, op, &new, &old);
            }
        }
        w.breaks
    }

    pub fn while_loop(&mut self, env: &mut Env, cond: &Expr, body: &Block) {
        let breaks = self.enter_loop(env, body, Some(cond));
        self.expr(env, cond);
        let mut inside = env.clone();
        self.assume_tested(&mut inside, cond, true);
        self.block(&mut inside, body);
        self.diverged = false;
        if !breaks {
            self.assume_tested(env, cond, false);
        }
    }

    pub fn for_loop(&mut self, env: &mut Env, name: &str, start: &Expr, end: &Expr, body: &Block, inclusive: bool) {
        self.expr(env, start);
        self.expr(env, end);
        // The bounds are evaluated once, before the body can change anything.
        let stable = !self.expr_has_effects(start) && !self.expr_has_effects(end);
        let from = self.scope.term(env, &mut self.atoms, start, &Binding::default()).filter(|_| stable);
        let to = self.scope.term(env, &mut self.atoms, end, &Binding::default()).filter(|_| stable);
        self.enter_loop(env, body, None);
        let mut inside = env.clone();
        let assigned_in_body = {
            let mut w = Writes::default();
            w.block(body);
            w.names.keys().cloned().collect::<HashSet<String>>().contains(name)
        };
        inside.assigned(name, &mut self.atoms);
        if !assigned_in_body {
            let place = Expr { id: start.id, span: start.span, kind: ExprKind::Ident(name.to_string()) };
            if let Some(i) = self.scope.term(&inside, &mut self.atoms, &place, &Binding::default()) {
                if let Some(from) = from {
                    self.cond().compare(&mut inside, BinOp::Ge, &i, &from);
                }
                if let Some(to) = to {
                    let op = if inclusive { BinOp::Le } else { BinOp::Lt };
                    self.cond().compare(&mut inside, op, &i, &to);
                }
            }
        }
        self.block(&mut inside, body);
        self.diverged = false;
    }
}
