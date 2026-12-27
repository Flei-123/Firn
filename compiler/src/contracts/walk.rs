// SPDX-License-Identifier: MPL-2.0
//! One forward pass over each function that has or meets a contract. No
//! fixpoint: a loop first gives everything its body writes a new name, then is
//! walked once. That keeps the answer deterministic and easy to mirror.

use crate::ast::{Block, Expr, ExprId, ExprKind, FnDecl, Program, Stmt, UnOp};
use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};
use crate::sema::TypeInfo;

use super::desugar::{strip_deref, Table};
use super::env::{Atoms, Env};
use super::linear::Lin;
use super::term::{Binding, Scope};
use super::walk_cond::Cond;

/// Outcome over all returns of one `ensures`.
pub(super) struct Returns {
    pub proven: bool,
}

/// What the walk collects for the rest of the compiler.
#[derive(Default)]
pub(super) struct Outcome {
    pub proven: HashSet<ExprId>,
    /// Call sites to redirect: call id -> new callee.
    pub redirect: HashMap<ExprId, String>,
}

pub(super) struct Walker<'a> {
    pub table: &'a Table,
    pub scope: Scope<'a>,
    pub atoms: Atoms,
    pub dg: &'a mut Diags,
    pub out: &'a mut Outcome,
    pub function: String,
    pub no_panic: bool,
    pub returns: Vec<Returns>,
    pub diverged: bool,
}

pub(super) fn run(prog: &mut Program, info: &TypeInfo, table: &Table, dg: &mut Diags) -> HashSet<ExprId> {
    let mut out = Outcome::default();
    for f in &prog.funcs {
        if !table.wrappers.contains(&f.name) && concerns(f, info, table) {
            walk_function(f, info, table, dg, &mut out);
        }
    }
    super::walk_call::redirect(prog, &out);
    out.proven
}

fn concerns(f: &FnDecl, info: &TypeInfo, table: &Table) -> bool {
    table.no_panic.contains(&f.name) || table.bodies.contains_key(&f.name) || calls_contract(&f.body, info, table)
}

fn calls_contract(b: &Block, info: &TypeInfo, table: &Table) -> bool {
    let mut found = false;
    each_expr(b, &mut |e| found |= callee_of(info, e).is_some_and(|n| table.contracts.contains_key(&n)));
    found
}

/// The function a call reaches: `x.m()` resolves to the method of the
/// receiver's type; anything unresolved keeps its spelling.
pub(super) fn callee_of(info: &TypeInfo, e: &Expr) -> Option<String> {
    let ExprKind::Call(n, args, _) = &e.kind else { return None };
    Some(crate::impls::call_target(&info.tcx, &info.fns, &info.expr_types, n, args).unwrap_or_else(|| n.clone()))
}

/// Code that may return from the function without the walk seeing where.
fn leaves_early(b: &Block) -> bool {
    let mut found = false;
    each_expr(b, &mut |e| {
        if let ExprKind::Call(n, _, _) = &e.kind {
            found |= ["__match", "__try", "__catch"].iter().any(|p| n.starts_with(p));
        }
    });
    found
}

pub(super) fn each_expr(b: &Block, f: &mut dyn FnMut(&Expr)) {
    fn deep(e: &Expr, f: &mut dyn FnMut(&Expr)) {
        f(e);
        crate::ast::walk::children(e, &mut |c| deep(c, f));
    }
    for s in &b.stmts {
        stmt_parts(s, &mut |part| match part {
            Part::Expr(e) => deep(e, f),
            Part::Block(inner) => each_expr(inner, f),
        });
    }
}

/// A direct expression or block of a statement.
pub(super) enum Part<'a> {
    Expr(&'a Expr),
    Block(&'a Block),
}

pub(super) fn stmt_parts<'a>(s: &'a Stmt, f: &mut dyn FnMut(Part<'a>)) {
    match s {
        Stmt::Let { init: e, .. } | Stmt::Step { target: e, .. } | Stmt::Expr(e) => f(Part::Expr(e)),
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            f(Part::Expr(target));
            f(Part::Expr(value));
        }
        Stmt::If { cond, then, els, .. } => {
            f(Part::Expr(cond));
            f(Part::Block(then));
            if let Some(e) = els {
                stmt_parts(e, f);
            }
        }
        Stmt::While { cond, body, .. } => {
            f(Part::Expr(cond));
            f(Part::Block(body));
        }
        Stmt::Return { value: Some(v), .. } => f(Part::Expr(v)),
        Stmt::For { start, end, body, .. } => {
            f(Part::Expr(start));
            f(Part::Expr(end));
            f(Part::Block(body));
        }
        Stmt::Defer(inner, ..) => stmt_parts(inner, f),
        Stmt::Block(b) => f(Part::Block(b)),
        Stmt::Return { value: None, .. } | Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

/// Locals that can change behind the walker's back: address taken, used as a
/// method receiver, or the function contains code it does not look into.
fn aliased_locals(f: &FnDecl, locals: &HashSet<String>) -> HashSet<String> {
    let mut out = HashSet::default();
    let mut hidden = false;
    each_expr(&f.body, &mut |e| match &e.kind {
        ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, a) => out.extend(root_name(a)),
        ExprKind::Lambda(_) => hidden = true,
        ExprKind::Call(n, args, _) if n.starts_with("method ") => {
            out.extend(args.first().and_then(root_name));
        }
        ExprKind::Call(n, _, _) if n.starts_with("__match") => hidden = true,
        _ => {}
    });
    if hidden {
        return locals.clone();
    }
    out
}

pub(super) fn root_name(e: &Expr) -> Option<String> {
    match &strip_deref(e).kind {
        ExprKind::Ident(n) => Some(n.clone()),
        ExprKind::Field(b, _, _) | ExprKind::Index(b, _) => root_name(b),
        _ => None,
    }
}

fn local_names(f: &FnDecl) -> HashSet<String> {
    fn collect(b: &Block, out: &mut HashSet<String>) {
        for s in &b.stmts {
            if let Stmt::Let { name, .. } | Stmt::For { name, .. } = s {
                out.insert(name.clone());
            }
            stmt_parts(s, &mut |part| {
                if let Part::Block(inner) = part {
                    collect(inner, out);
                }
            });
        }
    }
    let mut out: HashSet<String> = f.params.iter().map(|p| p.name.clone()).collect();
    collect(&f.body, &mut out);
    out
}

fn walk_function(f: &FnDecl, info: &TypeInfo, table: &Table, dg: &mut Diags, out: &mut Outcome) {
    let locals = local_names(f);
    let aliased = aliased_locals(f, &locals);
    let unchecked = f.attrs.iter().any(|a| a.name == "unchecked");
    let public = table.bodies.get(&f.name);
    let posts = table.posts.get(&f.name).map(Vec::as_slice).unwrap_or(&[]);
    let mut w = Walker {
        table,
        scope: Scope { info, locals, aliased, unchecked },
        atoms: Atoms::default(),
        dg,
        out,
        function: public.unwrap_or(&f.name).clone(),
        no_panic: table.no_panic.contains(&f.name),
        returns: posts.iter().map(|_| Returns { proven: true }).collect(),
        diverged: false,
    };
    let mut env = Env::default();
    // Every way into `f__impl` has checked or proven the `requires`.
    if let Some(c) = public.and_then(|p| table.contracts.get(p)) {
        for cond in &c.requires {
            w.cond().assume(&mut env, cond, true, &Binding::default());
        }
    }
    w.block(&mut env, &f.body);
    if !w.diverged {
        w.at_return(&env, None, f.body.end);
    }
    // A way out the walk does not see may break any `ensures`.
    let early = leaves_early(&f.body);
    let proven: Vec<ExprId> = posts.iter().zip(&w.returns).filter(|(_, r)| r.proven && !early).map(|(p, _)| p.check).collect();
    w.out.proven.extend(proven);
}

impl<'a> Walker<'a> {
    pub fn cond(&mut self) -> Cond<'_, 'a> {
        Cond { scope: &self.scope, atoms: &mut self.atoms }
    }

    /// An obligation that stays a run-time check.
    pub fn open(&mut self, span: Span, what: &str, known: &str) {
        if self.no_panic {
            self.dg.error(
                span,
                format!("#[no_panic] on '{}': cannot prove {what}; known here: {known}. A 'requires' stating it would close this", self.function),
            );
        }
    }

    fn at_return(&mut self, env: &Env, value: Option<&Expr>, span: Span) {
        let table = self.table;
        let Some(posts) = table.posts.get(&format!("{}__impl", self.function)) else { return };
        let result = value.and_then(|v| self.scope.term(env, &mut self.atoms, v, &Binding::default()));
        for (i, post) in posts.iter().enumerate() {
            let b = Binding { args: HashMap::default(), result: result.clone() };
            if self.cond().prove(env, &post.cond, true, &b) {
                continue;
            }
            self.returns[i].proven = false;
            let shown = super::text::show(&post.cond);
            let known = self.cond().known(env, &post.cond, &b);
            if self.cond().prove(env, &post.cond, false, &b) {
                self.dg.error(span, format!("'ensures {shown}' of '{}' is false at this return; known here: {known}", self.function));
            } else {
                self.open(span, &format!("'ensures {shown}'"), &known);
            }
        }
    }

    pub fn block(&mut self, env: &mut Env, b: &Block) {
        let outer = env.versions.clone();
        let mut declared = Vec::new();
        let mut deferred = false;
        for s in &b.stmts {
            if let Stmt::Let { name, .. } = s {
                declared.push(name.clone());
            }
            deferred |= matches!(s, Stmt::Defer(..));
            self.stmt(env, s);
            if self.diverged {
                break;
            }
        }
        if deferred {
            env.havoc(&self.scope.locals, &mut self.atoms);
        }
        // Leaving the block brings shadowed names back.
        for name in declared {
            match outer.get(&name) {
                Some(v) => env.versions.insert(name, *v),
                None => env.versions.remove(&name),
            };
        }
    }

    fn stmt(&mut self, env: &mut Env, s: &Stmt) {
        match s {
            Stmt::Let { name, init, .. } => self.define(env, name, init),
            Stmt::Assign { target, value, .. } => {
                self.expr(env, value);
                match &target.kind {
                    ExprKind::Ident(n) => self.bind(env, n, value),
                    _ => self.write(env, target),
                }
            }
            Stmt::AssignOp { target, op, value, span } => {
                self.expr(env, value);
                self.update(env, target, *op, Some(value), *span);
            }
            Stmt::Step { target, up, span } => {
                let op = if *up { crate::ast::BinOp::Add } else { crate::ast::BinOp::Sub };
                self.update(env, target, op, None, *span);
            }
            Stmt::If { cond, then, els, .. } => self.branch(env, cond, then, els.as_deref()),
            Stmt::While { cond, body, .. } => self.while_loop(env, cond, body),
            Stmt::For { name, start, end, body, inclusive, .. } => self.for_loop(env, name, start, end, body, *inclusive),
            Stmt::Return { value, span } => {
                if let Some(v) = value {
                    self.expr(env, v);
                }
                self.at_return(env, value.as_ref(), *span);
                self.diverged = true;
            }
            Stmt::Break(..) | Stmt::Continue(..) => self.diverged = true,
            Stmt::Defer(inner, ..) => {
                // Runs later, in a state nothing is known about.
                let mut later = env.clone();
                later.havoc(&self.scope.locals, &mut self.atoms);
                self.stmt(&mut later, inner);
                self.diverged = false;
            }
            Stmt::Expr(e) => self.expr(env, e),
            Stmt::Block(b) => self.block(env, b),
            Stmt::Error(_) => {}
        }
    }

    pub fn bind_value(&mut self, env: &mut Env, name: &str, value: Option<Lin>, at: &Expr) {
        env.assigned(name, &mut self.atoms);
        let Some(value) = value else { return };
        let place = Expr { id: at.id, span: at.span, kind: ExprKind::Ident(name.to_string()) };
        if let Some(new) = self.scope.term(env, &mut self.atoms, &place, &Binding::default()) {
            self.cond().compare(env, crate::ast::BinOp::Eq, &new, &value);
        }
    }

    /// `name = value`: the value is read before the name changes. A value
    /// whose evaluation changes something may have read older state.
    fn bind(&mut self, env: &mut Env, name: &str, value: &Expr) {
        let v = match self.expr_has_effects(value) {
            true => None,
            false => self.scope.term(env, &mut self.atoms, value, &Binding::default()),
        };
        self.bind_value(env, name, v, value);
        // A static is reachable by every function that reads it.
        if !self.scope.locals.contains(name) {
            env.memory_written(&mut self.atoms);
        }
    }

    /// Adds `cond` as a fact, unless evaluating it changed what it read.
    pub fn assume_tested(&mut self, env: &mut Env, cond: &Expr, want: bool) {
        if !self.expr_has_effects(cond) {
            self.cond().assume(env, cond, want, &Binding::default());
        }
    }

    fn define(&mut self, env: &mut Env, name: &str, init: &Expr) {
        self.expr(env, init);
        self.bind(env, name, init);
        self.learn_result(env, name, init);
    }

    fn update(&mut self, env: &mut Env, target: &Expr, op: crate::ast::BinOp, value: Option<&Expr>, span: Span) {
        let old = self.scope.term(env, &mut self.atoms, target, &Binding::default());
        let step = match value {
            Some(v) => self.scope.term(env, &mut self.atoms, v, &Binding::default()),
            None => Some(Lin::constant(1)),
        };
        let stable = !value.is_some_and(|v| self.expr_has_effects(v));
        let new = self.arithmetic_result(env, target, op, old, step, span).filter(|_| stable);
        match &target.kind {
            ExprKind::Ident(n) => self.bind_value(env, n, new, target),
            _ => self.write(env, target),
        }
    }

    /// A store through a field, index or pointer.
    fn write(&mut self, env: &mut Env, target: &Expr) {
        self.expr(env, target);
        // An element of an array or vector of integers cannot hold a length
        // or a field, so facts survive the store.
        if let ExprKind::Index(base, _) = &target.kind {
            if self.keeps_lengths(target, base) {
                return;
            }
        }
        env.memory_written(&mut self.atoms);
        if let Some(root) = root_name(target) {
            env.assigned(&root, &mut self.atoms);
        }
    }

    fn branch(&mut self, env: &mut Env, cond: &Expr, then: &Block, els: Option<&Stmt>) {
        self.expr(env, cond);
        let (mut yes, mut no) = (env.clone(), env.clone());
        self.assume_tested(&mut yes, cond, true);
        self.assume_tested(&mut no, cond, false);
        self.block(&mut yes, then);
        let yes_left = std::mem::take(&mut self.diverged);
        if let Some(e) = els {
            self.stmt(&mut no, e);
        }
        let no_left = std::mem::take(&mut self.diverged);
        match (yes_left, no_left) {
            (false, false) => env.join(&yes, &no, &mut self.atoms),
            (true, false) => *env = no,
            (false, true) => *env = yes,
            (true, true) => self.diverged = true,
        }
    }
}
