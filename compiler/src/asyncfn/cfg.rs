// SPDX-License-Identifier: MPL-2.0
//! Cuts an async body into states: a state ends at an `.await`, at a jump or
//! where control flow containing an `.await` forks or joins.

use super::hoist::Hoist;
use super::sigs::Sigs;
use super::{await_inner, await_spans, ty_text, JUMP_PREFIX};
use crate::ast::*;
use crate::diag::{Diags, Span};
use crate::fx::HashMap;

pub(super) struct Local {
    pub name: String,
    pub ty: Option<TypeExpr>,
    pub mutable: bool,
    pub span: Span,
    pub param: bool,
}

pub(super) enum Bind {
    Let { name: String, mutable: bool },
    Assign(Expr),
    Discard,
    Return,
}

/// What a state does first: it consumes the future of the await before it.
pub(super) struct Take {
    pub bind: Bind,
    pub ty: TypeExpr,
    pub slot: usize,
}

pub(super) enum Term {
    /// Falls off the body (or ends in the user's own `return`).
    End,
    Await { expr: Expr, slot: usize, next: usize },
    Goto(usize),
    Branch { cond: Expr, then: usize, els: usize },
}

/// A `break`/`continue` nested in a statement that stays whole.
pub(super) struct Jump {
    pub target: usize,
    /// Locals in scope where it stands.
    pub scope: Vec<usize>,
}

pub(super) struct State {
    pub visible: Vec<usize>,
    pub declared: Vec<usize>,
    pub take: Option<Take>,
    pub stmts: Vec<Stmt>,
    pub jumps: Vec<usize>,
    pub term: Term,
    /// Ends in `return`: nothing may follow it.
    pub closed: bool,
}

pub(super) struct Graph {
    pub states: Vec<State>,
    pub locals: Vec<Local>,
    pub jumps: Vec<Jump>,
    /// Result type of every await, indexed by its future slot.
    pub slots: Vec<TypeExpr>,
}

pub(super) struct Builder<'a, 'd> {
    sigs: &'a Sigs,
    ret: &'a TypeExpr,
    dg: &'d mut Diags,
    pub(super) hoist: Hoist,
    graph: Graph,
    cur: usize,
    scope: Vec<usize>,
    /// (continue target, break target) of every loop that was split.
    loops: Vec<(usize, usize)>,
    types: HashMap<String, TypeExpr>,
    hidden: usize,
    ok: bool,
}

impl<'a, 'd> Builder<'a, 'd> {
    pub(super) fn new(sigs: &'a Sigs, ret: &'a TypeExpr, hoist: Hoist, dg: &'d mut Diags) -> Self {
        let graph = Graph { states: Vec::new(), locals: Vec::new(), jumps: Vec::new(), slots: Vec::new() };
        let mut b = Builder {
            sigs,
            ret,
            dg,
            hoist,
            graph,
            cur: 0,
            scope: Vec::new(),
            loops: Vec::new(),
            types: HashMap::default(),
            hidden: 0,
            ok: true,
        };
        b.cur = b.new_state();
        b
    }

    pub(super) fn build(mut self, params: &[Param], body: Vec<Stmt>) -> (Option<Graph>, u32) {
        for p in params {
            let id = self.declare(&p.name, Some(p.ty.clone()), false, p.span);
            self.graph.locals[id].param = true;
            self.graph.states[self.cur].declared.pop();
        }
        self.graph.states[self.cur].visible = self.scope.clone();
        self.block(body);
        let next_id = self.hoist.next_id();
        (self.ok.then_some(self.graph), next_id)
    }

    fn new_state(&mut self) -> usize {
        self.graph.states.push(State {
            visible: self.scope.clone(),
            declared: Vec::new(),
            take: None,
            stmts: Vec::new(),
            jumps: Vec::new(),
            term: Term::End,
            closed: false,
        });
        self.graph.states.len() - 1
    }

    fn declare(&mut self, name: &str, ty: Option<TypeExpr>, mutable: bool, span: Span) -> usize {
        if let Some(t) = &ty {
            self.types.insert(name.to_string(), t.clone());
        }
        let id = self.graph.locals.len();
        self.graph.locals.push(Local { name: name.to_string(), ty, mutable, span, param: false });
        self.scope.push(id);
        self.graph.states[self.cur].declared.push(id);
        id
    }

    fn goto_if_open(&mut self, from: usize, to: usize) {
        let st = &mut self.graph.states[from];
        if !st.closed && matches!(st.term, Term::End) {
            st.term = Term::Goto(to);
        }
    }

    /// Code behind a `return`/`break` still has to be checked, in a state
    /// that nothing jumps to.
    fn close(&mut self) {
        self.graph.states[self.cur].closed = true;
        self.cur = self.new_state();
    }

    fn unsupported(&mut self, sp: Span) {
        self.ok = false;
        self.dg.error_help(
            sp,
            "`.await` is not supported in this position",
            "await in a statement of the async fn, also inside `if`, `while`, `for` or a block; not in `defer`, a closure or the right side of `&&` / `||`",
        );
    }

    fn infer_fail(&mut self, sp: Span) {
        self.ok = false;
        self.dg.error_help(
            sp,
            "cannot infer the result type of this `.await`",
            "write the type: `let x: T = f().await`",
        );
    }

    fn block(&mut self, stmts: Vec<Stmt>) {
        let depth = self.scope.len();
        for s in stmts {
            self.stmt(s);
        }
        self.scope.truncate(depth);
    }

    fn stmt(&mut self, s: Stmt) {
        if await_spans(&s).is_empty() {
            return self.plain(s);
        }
        let mut hoisted = self.hoist.stmt(s);
        let Some(last) = hoisted.pop() else { return };
        for pre in hoisted {
            self.lowered(pre);
        }
        self.lowered(last);
    }

    /// A statement whose nested awaits have been hoisted already.
    fn lowered(&mut self, s: Stmt) {
        if await_spans(&s).is_empty() {
            return self.plain(s);
        }
        match s {
            Stmt::Let { name, mutable, ty, init, span } if await_inner(&init).is_some() => {
                let known = ty.or_else(|| self.sigs.of_expr(await_inner(&init)?, &self.types));
                let Some(known) = known else { return self.infer_fail(span) };
                self.await_point(init, known, Bind::Let { name, mutable });
            }
            Stmt::Assign { target, value, span } if await_inner(&value).is_some() => {
                let declared = match &target.kind {
                    ExprKind::Ident(n) => self.types.get(n).cloned(),
                    _ => None,
                };
                let known = declared.or_else(|| self.sigs.of_expr(await_inner(&value)?, &self.types));
                let Some(known) = known else { return self.infer_fail(span) };
                self.await_point(value, known, Bind::Assign(target));
            }
            Stmt::Expr(e) if await_inner(&e).is_some() => {
                let known = self.sigs.of_expr(await_inner(&e).unwrap_or(&e), &self.types);
                let Some(known) = known else { return self.infer_fail(e.span) };
                self.await_point(e, known, Bind::Discard);
            }
            Stmt::Return { value: Some(v), .. } if await_inner(&v).is_some() => {
                let ty = self.ret.clone();
                self.await_point(v, ty, Bind::Return);
            }
            Stmt::If { cond, then, els, .. } => self.if_stmt(cond, then, els),
            Stmt::While { cond, body, .. } => self.while_stmt(cond, body),
            // `await` inside `for x in v`: types are not known yet, so only sequences work
            Stmt::For { ref name, .. } if crate::forloop::is_marker(name) => {
                let walk = crate::forloop::assume_sequence(s, self.hoist.ids_mut());
                self.stmt(walk)
            }
            Stmt::For { name, start, end, body, inclusive, name_span, .. } => {
                self.for_stmt(name, start, end, body, inclusive, name_span)
            }
            Stmt::Block(b) => self.block(b.stmts),
            other => {
                let sp = await_spans(&other).first().copied().unwrap_or(other.span());
                self.unsupported(sp);
            }
        }
    }

    fn await_point(&mut self, awaited: Expr, ty: TypeExpr, bind: Bind) {
        let ExprKind::Field(inner, _, _) = awaited.kind else { return };
        if let Some(sp) = await_spans(&Stmt::Expr((*inner).clone())).first() {
            return self.unsupported(*sp);
        }
        let slot = self.graph.slots.len();
        self.graph.slots.push(ty.clone());
        let from = self.cur;
        let next = self.new_state();
        self.graph.states[from].term = Term::Await { expr: *inner, slot, next };
        self.cur = next;
        let returns = matches!(bind, Bind::Return);
        if let Bind::Let { name, mutable } = &bind {
            let span = awaited.span;
            self.declare(&name.clone(), Some(ty.clone()), *mutable, span);
        }
        self.graph.states[next].take = Some(Take { bind, ty, slot });
        if returns {
            self.close();
        }
    }

    fn plain(&mut self, mut s: Stmt) {
        let split_loop = self.loops.last().copied();
        match (&s, split_loop) {
            (Stmt::Break(..), Some((_, brk))) => return self.jump_now(brk),
            (Stmt::Continue(..), Some((cont, _))) => return self.jump_now(cont),
            (Stmt::Return { .. }, _) => {
                self.graph.states[self.cur].stmts.push(s);
                return self.close();
            }
            _ => {}
        }
        if let Some(targets) = split_loop {
            self.mark_jumps(&mut s, targets);
        }
        if let Stmt::Let { name, mutable, ty, span, .. } = &s {
            self.declare(&name.clone(), ty.clone(), *mutable, *span);
        }
        self.graph.states[self.cur].stmts.push(s);
    }

    fn jump_now(&mut self, target: usize) {
        self.graph.states[self.cur].term = Term::Goto(target);
        self.cur = self.new_state();
    }

    /// Nested `break`/`continue` leave the state function, so they become
    /// marker calls that the generator replaces with a state switch. Inner
    /// loops keep theirs.
    fn mark_jumps(&mut self, s: &mut Stmt, targets: (usize, usize)) {
        let target = match s {
            Stmt::Break(sp, _) => Some((targets.1, *sp)),
            Stmt::Continue(sp, _) => Some((targets.0, *sp)),
            Stmt::If { then, els, .. } => {
                for x in &mut then.stmts {
                    self.mark_jumps(x, targets);
                }
                if let Some(e) = els {
                    self.mark_jumps(e, targets);
                }
                None
            }
            Stmt::Block(b) => {
                for x in &mut b.stmts {
                    self.mark_jumps(x, targets);
                }
                None
            }
            _ => None,
        };
        let Some((target, span)) = target else { return };
        let id = self.graph.jumps.len();
        self.graph.jumps.push(Jump { target, scope: self.scope.clone() });
        self.graph.states[self.cur].jumps.push(id);
        let name = format!("{}{}", JUMP_PREFIX, id);
        let call = self.hoist.expr_of(span, ExprKind::Call(name, Vec::new(), span));
        *s = Stmt::Expr(call);
    }

    fn if_stmt(&mut self, cond: Expr, then: Block, els: Option<Box<Stmt>>) {
        let from = self.cur;
        let then_at = self.new_state();
        self.cur = then_at;
        self.block(then.stmts);
        let then_end = self.cur;
        let else_at = self.new_state();
        self.cur = else_at;
        if let Some(e) = els {
            self.block(vec![*e]);
        }
        let else_end = self.cur;
        let join = self.new_state();
        self.graph.states[from].term = Term::Branch { cond, then: then_at, els: else_at };
        self.goto_if_open(then_end, join);
        self.goto_if_open(else_end, join);
        self.cur = join;
    }

    fn while_stmt(&mut self, mut cond: Expr, body: Block) {
        let from = self.cur;
        let head = self.new_state();
        self.graph.states[from].term = Term::Goto(head);
        self.cur = head;
        for pre in self.hoist.expr(&mut cond) {
            self.lowered(pre);
        }
        let test = self.cur;
        let body_at = self.new_state();
        let exit = self.new_state();
        // `while true` has no way out but `break`: a branch to `exit` would
        // make the code behind it look reachable.
        self.graph.states[test].term = if matches!(cond.kind, ExprKind::Bool(true)) {
            Term::Goto(body_at)
        } else {
            Term::Branch { cond, then: body_at, els: exit }
        };
        self.loop_body(body_at, body.stmts, head, exit);
    }

    fn loop_body(&mut self, at: usize, stmts: Vec<Stmt>, again: usize, exit: usize) {
        self.cur = at;
        self.loops.push((again, exit));
        self.block(stmts);
        self.loops.pop();
        let end = self.cur;
        self.goto_if_open(end, again);
        self.cur = exit;
    }

    fn range_ty(&self, start: &Expr, end: &Expr) -> Option<TypeExpr> {
        let typed = |e: &Expr| match &e.kind {
            ExprKind::Cast(_, t) => Some(t.clone()),
            ExprKind::Ident(n) => self.types.get(n).cloned(),
            _ => None,
        };
        let literal = |e: &Expr| matches!(e.kind, ExprKind::Int(_));
        typed(start)
            .or_else(|| typed(end))
            .or_else(|| (literal(start) && literal(end)).then(|| TypeExpr::Named("i32".to_string(), start.span)))
    }

    /// A counted loop with a hidden counter; the loop variable is a fresh
    /// `let` in every round, so the user's code cannot assign to it.
    fn for_stmt(&mut self, name: String, start: Expr, end: Expr, body: Block, inclusive: bool, span: Span) {
        let Some(ty) = self.range_ty(&start, &end) else {
            self.ok = false;
            return self.dg.error_help(
                span,
                "cannot infer the type of this loop variable across `.await`",
                "write e.g. 'for i in 0 as usize..n'",
            );
        };
        let depth = self.scope.len();
        let k = self.hidden;
        self.hidden += 1;
        let (at, last) = (format!("__for{}", k), format!("__end{}", k));
        for (hidden, mutable, init) in [(&at, true, start), (&last, false, end)] {
            let decl = Stmt::Let { name: hidden.clone(), mutable, ty: Some(ty.clone()), init, span };
            self.plain(decl);
        }
        let from = self.cur;
        let head = self.new_state();
        let body_at = self.new_state();
        let step = self.new_state();
        let exit = self.new_state();
        self.graph.states[from].term = Term::Goto(head);
        let op = if inclusive { BinOp::Le } else { BinOp::Lt };
        let more = self.compare(op, &at, &last, span);
        self.graph.states[head].term = Term::Branch { cond: more, then: body_at, els: exit };
        let value = self.hoist.expr_of(span, ExprKind::Ident(at.clone()));
        let mut stmts = vec![Stmt::Let { name, mutable: false, ty: Some(ty), init: value, span }];
        stmts.extend(body.stmts);
        self.loop_body(body_at, stmts, step, exit);
        self.step_state(step, head, exit, &at, &last, inclusive, span);
        self.cur = exit;
        self.scope.truncate(depth);
    }

    fn compare(&mut self, op: BinOp, a: &str, b: &str, span: Span) -> Expr {
        let lhs = self.hoist.expr_of(span, ExprKind::Ident(a.to_string()));
        let rhs = self.hoist.expr_of(span, ExprKind::Ident(b.to_string()));
        self.hoist.expr_of(span, ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)))
    }

    /// `..=` must not step past the end value: it may be the largest one of
    /// its type, and the addition would panic.
    #[allow(clippy::too_many_arguments)]
    fn step_state(&mut self, step: usize, head: usize, exit: usize, at: &str, last: &str, inclusive: bool, span: Span) {
        let mut inc = step;
        if inclusive {
            inc = self.new_state();
            let done = self.compare(BinOp::Eq, at, last, span);
            self.graph.states[step].term = Term::Branch { cond: done, then: exit, els: inc };
        }
        let target = self.hoist.expr_of(span, ExprKind::Ident(at.to_string()));
        let add = Stmt::Step { target, up: true, span };
        self.graph.states[inc].stmts.push(add);
        self.graph.states[inc].term = Term::Goto(head);
    }
}

/// Names of the locals that must live in the frame: mentioned by a state that
/// did not declare them.
pub(super) fn framed(g: &Graph, mentions: impl Fn(&State, &str) -> bool) -> Vec<bool> {
    let mut out: Vec<bool> = g.locals.iter().map(|l| l.param).collect();
    for st in &g.states {
        for &id in &st.visible {
            if mentions(st, &g.locals[id].name) {
                out[id] = true;
            }
        }
    }
    out
}

/// One frame field per name: two locals may share it only if they have the
/// same type and are never alive together.
pub(super) fn frame_fields(g: &Graph, framed: &[bool], fname: &str, dg: &mut Diags) -> Option<Vec<(String, TypeExpr)>> {
    let mut fields: Vec<(String, TypeExpr)> = Vec::new();
    for (id, l) in g.locals.iter().enumerate() {
        if !framed[id] {
            continue;
        }
        let Some(ty) = &l.ty else {
            dg.error_help(
                l.span,
                format!("'{}' is used after an `.await` and needs a type", l.name),
                "write the type: `let x: T = ...`",
            );
            return None;
        };
        let nested = g.states.iter().any(|s| {
            let live = s.visible.iter().chain(&s.declared);
            s.visible.contains(&id) && live.filter(|&&o| framed[o] && g.locals[o].name == l.name).count() > 1
        });
        let old = fields.iter().find(|f| f.0 == l.name);
        if nested || old.is_some_and(|f| ty_text(&f.1) != ty_text(ty)) {
            dg.error(l.span, format!("async fn '{}': '{}' is declared twice across an await", fname, l.name));
            return None;
        }
        if old.is_none() {
            fields.push((l.name.clone(), ty.clone()));
        }
    }
    Some(fields)
}
