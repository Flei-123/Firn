// SPDX-License-Identifier: MPL-2.0
//! Typed expansion of `??`, `?.` and `??=` (parsed by coalesce.rs).
//!
//! Each round type checks the program, then rewrites every marker whose types
//! are known, innermost first, into ordinary nodes. `?.` may need a new
//! `Option[R]` instance; it is expanded before the next round.
use crate::ast::{Block, Expr, ExprKind, Program, Stmt, TypeExpr};
use crate::coalesce::{is_marker, CHAIN, COALESCE, FILL};
use crate::diag::{Diags, Span};
use crate::fx::HashSet;
use crate::opexpand::Typed;
use crate::sema_generic::{self, Instantiation};
use crate::sema_match::{match_index_of, put_match, take_match};
use crate::types::{Type, TypeCtx};

struct Round<'a> {
    tcx: TypeCtx,
    types: Vec<Type>,
    next: u32,
    rewritten: usize,
    /// index expressions whose base the probe could not type
    untyped: usize,
    new_instance: bool,
    dg: &'a mut Diags,
}

pub(crate) fn apply(prog: &mut Program, dg: &mut Diags) {
    if !has_markers(prog) && !crate::opexpand::declares_index(prog) {
        return;
    }
    while !dg.has_errors() {
        let mut scratch = Diags::probe();
        let bodies = candidate_bodies(prog);
        let (tcx, types, fns) = crate::gc::preserved(|| crate::sema::probe_types(prog, bodies, &mut scratch));
        let mut round =
            Round { tcx, types, next: prog.expr_count, rewritten: 0, untyped: 0, new_instance: false, dg: &mut *dg };
        visit_program(prog, &mut |node| match node {
            Node::Expr(e) => {
                round.resolve(e);
                round.typed(&fns).expr(e);
            }
            Node::Stmt(s) => round.typed(&fns).stmt(s),
        });
        let (next, rewritten, untyped, new_instance) = (round.next, round.rewritten, round.untyped, round.new_instance);
        prog.expr_count = next;
        if new_instance {
            crate::mono::expand_late(prog, dg);
        }
        // another probe is only worth it when something is still waiting for a type
        if rewritten == 0 || (untyped == 0 && !new_instance && !has_markers(prog)) {
            break;
        }
    }
    // What is left could not be typed: drop the markers so that the type
    // checker reports the underlying mistake and nothing about them.
    visit_program(prog, &mut |node| {
        if let Node::Expr(e) = node {
            drop_marker(e);
        }
    });
}

/// Does `e` wait for the probe, whatever its type turns out to be?
fn is_pending_marker(e: &Expr) -> bool {
    is_marker(e, COALESCE) || is_marker(e, CHAIN) || is_marker(e, FILL) || crate::opexpand::is_intrinsic(e)
}

fn has_markers(prog: &mut Program) -> bool {
    let mut found = false;
    visit_program(prog, &mut |node| {
        if let Node::Expr(e) = node {
            found = found || is_pending_marker(e);
        }
    });
    found
}

/// The functions the probe has to type: those with a marker or an `a[i]`.
fn candidate_bodies(prog: &mut Program) -> HashSet<usize> {
    let mut bodies = HashSet::default();
    for (i, func) in prog.funcs.iter_mut().enumerate() {
        visit_block(&mut func.body, &mut |node| {
            if let Node::Expr(e) = node {
                if is_pending_marker(e) || matches!(e.kind, ExprKind::Index(..)) {
                    bodies.insert(i);
                }
            }
        });
    }
    bodies
}

fn drop_marker(e: &mut Expr) {
    let left = match &mut e.kind {
        ExprKind::IfElse(_, then, other) if is_marker(other, CHAIN) => Some((**then).clone()),
        ExprKind::IfElse(_, _, other) if is_marker(other, COALESCE) => {
            take_argument(other, 0);
            None
        }
        ExprKind::Call(name, args, _) if name == FILL => args.pop(),
        _ => None,
    };
    if let Some(kept) = left {
        *e = kept;
    }
}

/// Replaces the marker call `e` by one of its arguments.
fn take_argument(e: &mut Expr, i: usize) {
    if let ExprKind::Call(_, args, _) = &mut e.kind {
        if i < args.len() {
            *e = args.swap_remove(i);
        }
    }
}

impl Round<'_> {
    /// The type of `e`, once the probe knows it.
    fn ty(&self, e: &Expr) -> Option<Type> {
        match self.types.get(e.id as usize) {
            Some(Type::Error) | None => None,
            Some(t) => Some(t.clone()),
        }
    }

    fn payload(&self, t: &Type) -> Option<Type> {
        let Type::Struct(i) = t else { return None };
        let s = self.tcx.structs.get(*i)?;
        // By mangled name: instances that only appear inside a generic body
        // are not in the registry (same rule as lib/firnc1/optsugar.fi).
        if !s.name.starts_with("Option__") {
            return None;
        }
        s.fields.iter().find(|f| f.name == "val").map(|f| f.ty.clone())
    }

    fn resolve(&mut self, e: &mut Expr) {
        match &e.kind {
            ExprKind::IfElse(_, _, other) if is_marker(other, COALESCE) => self.coalesce(e),
            ExprKind::IfElse(_, _, other) if is_marker(other, CHAIN) => self.chain(e),
            ExprKind::Call(name, _, _) if name == FILL => self.fill(e),
            _ => {}
        }
    }

    /// The `Option[T]` type on the left of `op`, with the operator's position.
    fn subject(&mut self, has: &Expr, op: &str) -> Option<(Type, Type)> {
        let ExprKind::Field(base, _, at) = &has.kind else { return None };
        let t = self.ty(base)?;
        match self.payload(&t) {
            Some(inner) => Some((t, inner)),
            None => {
                self.reject(*at, op, &t);
                None
            }
        }
    }

    fn reject(&mut self, at: Span, op: &str, found: &Type) {
        let name = self.tcx.name_of(found);
        self.dg.error(at, format!("'{}' needs an Option[T] on the left, found {}", op, name));
    }

    fn coalesce(&mut self, e: &mut Expr) {
        let ExprKind::IfElse(has, then, other) = &mut e.kind else { return };
        let Some((option, _)) = self.subject(has, COALESCE) else { return };
        let ExprKind::Call(_, args, _) = &other.kind else { return };
        let Some(right) = args.first().and_then(|a| self.ty(a)) else { return };
        take_argument(other, 0);
        // `a ?? b` with `b: Option[T]` keeps the whole option on the left.
        if right == option {
            if let ExprKind::Field(base, _, _) = &has.kind {
                let whole = (**base).clone();
                **then = self.fresh(whole);
            }
        }
        self.rewritten += 1;
    }

    fn chain(&mut self, e: &mut Expr) {
        let span = e.span;
        let ExprKind::IfElse(has, then, other) = &mut e.kind else { return };
        if self.subject(has, CHAIN).is_none() {
            return;
        }
        let Some(result) = self.ty(then) else { return };
        if result == Type::Void {
            self.dg.error(span, "'?.' on a call without a result cannot be used as a value".to_string());
            return;
        }
        let target = match self.payload(&result) {
            Some(inner) => inner,
            None => {
                let value = std::mem::replace(&mut **then, self.node(span, ExprKind::Int(0)));
                let te = self.type_expr(&result, span);
                **then = self.option_call("opt_some", te, vec![value], span);
                result
            }
        };
        let te = self.type_expr(&target, span);
        **other = self.option_call("opt_none", te, Vec::new(), span);
        self.rewritten += 1;
    }

    fn fill(&mut self, e: &mut Expr) {
        let span = e.span;
        let ExprKind::Call(_, args, _) = &e.kind else { return };
        let (Some(option), Some(value)) = (args.first().and_then(|a| self.ty(a)), args.get(1).and_then(|a| self.ty(a))) else {
            return;
        };
        let Some(inner) = self.payload(&option) else {
            self.reject(span, FILL, &option);
            return;
        };
        take_argument(e, 1);
        if value != option {
            let held = std::mem::replace(e, self.node(span, ExprKind::Int(0)));
            let te = self.type_expr(&inner, span);
            *e = self.option_call("opt_some", te, vec![held], span);
        }
        self.rewritten += 1;
    }

    fn typed<'b>(&'b mut self, fns: &'b crate::fx::HashMap<String, crate::sema::FnSig>) -> Typed<'b> {
        Typed {
            tcx: &self.tcx,
            types: &self.types,
            fns,
            next: &mut self.next,
            rewritten: &mut self.rewritten,
            untyped: &mut self.untyped,
            dg: &mut *self.dg,
        }
    }

    fn node(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = self.next;
        self.next += 1;
        Expr { id, kind, span }
    }

    fn fresh(&mut self, mut e: Expr) -> Expr {
        crate::mono::renumber_expr(&mut e, &mut self.next);
        e
    }

    /// A call of `opt_some[T]` / `opt_none[T]`, recording the instances.
    fn option_call(&mut self, base: &str, payload: TypeExpr, args: Vec<Expr>, span: Span) -> Expr {
        let name = self.instance(base, payload.clone(), span, true);
        self.instance("Option", payload, span, false);
        self.node(span, ExprKind::Call(name, args, span))
    }

    fn instance(&mut self, base: &str, payload: TypeExpr, span: Span, is_fn: bool) -> String {
        let args = vec![payload];
        let mangled = sema_generic::mangle(base, &args);
        if sema_generic::instantiation(&mangled).is_none() {
            self.new_instance = true;
            sema_generic::record_inst(
                &mangled,
                Instantiation { base: base.to_string(), args, span, is_abstract: false, is_fn },
            );
        }
        mangled
    }

    fn type_expr(&self, t: &Type, span: Span) -> TypeExpr {
        match t {
            Type::Ptr { mutable, reference, inner } => {
                TypeExpr::Ptr { mutable: *mutable, reference: *reference, inner: Box::new(self.type_expr(inner, span)), span }
            }
            Type::Array(elem, len) => {
                TypeExpr::Array { elem: Box::new(self.type_expr(elem, span)), len: *len, span }
            }
            _ => TypeExpr::Named(self.tcx.name_of(t), span),
        }
    }
}

/// What the visitor hands out.
enum Node<'a> {
    Expr(&'a mut Expr),
    Stmt(&'a mut Stmt),
}

/// Every expression of every function, children first, and every statement,
/// before its children; `match` arms and value blocks live in the registry of
/// sema_match.rs and are visited through it.
fn visit_program(prog: &mut Program, f: &mut dyn FnMut(Node)) {
    for func in prog.funcs.iter_mut() {
        visit_block(&mut func.body, f);
    }
}

fn visit_block(b: &mut Block, f: &mut dyn FnMut(Node)) {
    for s in b.stmts.iter_mut() {
        visit_stmt(s, f);
    }
}

fn visit_stmt(s: &mut Stmt, f: &mut dyn FnMut(Node)) {
    f(Node::Stmt(s));
    match s {
        Stmt::Let { init, .. } => visit(init, f),
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            visit(target, f);
            visit(value, f);
        }
        Stmt::Step { target, .. } => visit(target, f),
        Stmt::If { cond, then, els, .. } => {
            visit(cond, f);
            visit_block(then, f);
            if let Some(e) = els {
                visit_stmt(e, f);
            }
        }
        Stmt::While { cond, body, .. } => {
            visit(cond, f);
            visit_block(body, f);
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                visit(v, f);
            }
        }
        Stmt::For { start, end, body, .. } => {
            visit(start, f);
            visit(end, f);
            visit_block(body, f);
        }
        Stmt::Defer(inner, _, _) => visit_stmt(inner, f),
        Stmt::Expr(e) => visit(e, f),
        Stmt::Block(b) => visit_block(b, f),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

fn visit(e: &mut Expr, f: &mut dyn FnMut(Node)) {
    let registered = match &e.kind {
        ExprKind::Call(name, _, _) => match_index_of(name),
        _ => None,
    };
    if let Some((idx, mut info)) = registered.and_then(|i| take_match(i).map(|info| (i, info))) {
        visit(&mut info.subject, f);
        for arm in info.arms.iter_mut() {
            visit_block(&mut arm.body, f);
        }
        put_match(idx, info);
    } else if let ExprKind::Lambda(d) = &mut e.kind {
        visit_block(&mut d.body, f);
    } else {
        crate::ast::walk::children_mut(e, &mut |child| visit(child, f));
    }
    f(Node::Expr(e));
}
