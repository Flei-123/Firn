// SPDX-License-Identifier: MPL-2.0
//! Splits `fn f .. requires R ensures E { body }` into
//!
//! * `f__impl`: the body,
//! * `f__post`: calls it and checks `E` (only with `ensures`),
//! * `f`: checks `R`, then calls the above.
//!
//! Function values, `dyn`, `extern` callers and every call the prover does not
//! see keep using `f`, so an unchecked entry is never reached by accident.

use crate::ast::{Block, Expr, ExprKind, FnDecl, Program, Stmt, TypeExpr, UnOp};
use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};

use super::{parse, purity, text, CHECK, RESULT};

pub(super) struct Contract {
    pub params: Vec<String>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    /// Entry without the `requires` checks, for proven calls.
    pub unchecked_entry: String,
}

/// One `ensures` clause: the check call in `f__post`, tried at each return of `f__impl`.
pub(super) struct Post {
    pub check: crate::ast::ExprId,
    pub cond: Expr,
}

#[derive(Default)]
pub(super) struct Table {
    /// By the public name `f`.
    pub contracts: HashMap<String, Contract>,
    /// By `f__impl`.
    pub posts: HashMap<String, Vec<Post>>,
    /// `f__impl` -> `f`, to hand the `requires` to the body as facts.
    pub bodies: HashMap<String, String>,
    pub no_panic: HashSet<String>,
    pub pure: HashSet<String>,
    /// Generated functions: their checks are never proven from their callers.
    pub wrappers: HashSet<String>,
}

impl Table {
    pub fn is_empty(&self) -> bool {
        self.contracts.is_empty() && self.no_panic.is_empty()
    }
}

struct Builder<'a> {
    next_id: u32,
    messages: &'a mut HashMap<crate::ast::ExprId, String>,
}

impl Builder<'_> {
    fn expr(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = self.next_id;
        self.next_id += 1;
        Expr { id, span, kind }
    }

    fn ident(&mut self, span: Span, name: &str) -> Expr {
        self.expr(span, ExprKind::Ident(name.to_string()))
    }

    fn check(&mut self, cond: &Expr, message: String) -> (crate::ast::ExprId, Stmt) {
        let mut cond = cond.clone();
        crate::mono::renumber_expr(&mut cond, &mut self.next_id);
        let span = cond.span;
        let call = self.expr(span, ExprKind::Call(CHECK.to_string(), vec![cond], span));
        let ExprKind::Call(_, args, _) = &call.kind else { unreachable!("built above") };
        let key = args[0].id;
        self.messages.insert(key, message);
        (key, Stmt::Expr(call))
    }

    /// `target(params..)`, as a `return` when there is a result.
    fn forward(&mut self, f: &FnDecl, target: &str) -> Expr {
        let args = f.params.iter().map(|p| self.ident(f.span, &p.name)).collect();
        self.expr(f.span, ExprKind::Call(target.to_string(), args, f.span))
    }
}

pub(super) fn apply(prog: &mut Program, dg: &mut Diags, messages: &mut HashMap<crate::ast::ExprId, String>) -> Table {
    let mut table = Table::default();
    for f in &prog.funcs {
        if f.attrs.iter().any(|a| a.name == "no_panic") {
            table.no_panic.insert(f.name.clone());
        }
    }
    if !prog.funcs.iter().any(|f| first_marker(f)) {
        if !table.no_panic.is_empty() {
            table.pure = purity::pure_functions(prog);
        }
        return table;
    }
    let mut b = Builder { next_id: prog.expr_count, messages };
    let mut split: Vec<(usize, Vec<Expr>, Vec<Expr>)> = Vec::new();
    for (i, f) in prog.funcs.iter_mut().enumerate() {
        if first_marker(f) {
            let (requires, ensures) = take_markers(f);
            split.push((i, requires, ensures));
        }
    }
    table.pure = purity::pure_functions(prog);
    for (i, requires, ensures) in split {
        for c in &requires {
            demand_pure(c, c, &table.pure, dg);
        }
        for c in &ensures {
            // `old(..)` is no function: look past it at what it wraps.
            let mut inner = c.clone();
            strip_old(&mut inner);
            demand_pure(&inner, c, &table.pure, dg);
        }
        split_one(prog, i, requires, ensures, &mut b, &mut table);
    }
    prog.expr_count = b.next_id;
    table
}

fn demand_pure(cond: &Expr, source: &Expr, pure: &HashSet<String>, dg: &mut Diags) {
    if !purity::is_pure_condition(cond, pure) {
        let shown = text::show(source);
        dg.error(source.span, format!("a contract condition must be free of side effects: '{shown}'"));
    }
}

fn strip_old(e: &mut Expr) {
    if let ExprKind::Call(n, args, _) = &e.kind {
        if n == "old" && args.len() == 1 {
            *e = args[0].clone();
        }
    }
    crate::ast::walk::children_mut(e, &mut strip_old);
}

fn marker_of(s: &Stmt) -> Option<(&str, &Expr)> {
    let Stmt::Expr(e) = s else { return None };
    match &e.kind {
        ExprKind::Call(n, args, _) if n == parse::REQUIRES || n == parse::ENSURES => Some((n, args.first()?)),
        _ => None,
    }
}

pub(crate) fn is_clause(s: &Stmt) -> bool {
    marker_of(s).is_some()
}

/// The `requires` and `ensures` conditions of a function `apply` has not split yet.
pub(crate) fn clauses_of(f: &FnDecl) -> (Vec<&Expr>, Vec<&Expr>) {
    let (mut requires, mut ensures) = (Vec::new(), Vec::new());
    for (marker, cond) in f.body.stmts.iter().filter_map(marker_of) {
        if marker == parse::REQUIRES {
            requires.push(cond);
        } else {
            ensures.push(cond);
        }
    }
    (requires, ensures)
}

/// The effect free functions of a program before `apply`: the clause markers
/// are calls and would otherwise count against every function that has one.
pub(crate) fn pure_without_clauses(prog: &Program) -> HashSet<String> {
    let mut copy = prog.clone();
    // generics are not expanded yet: without them every caller would look impure
    copy.funcs.extend(crate::sema_generic::fn_decls_before_expansion());
    for f in copy.funcs.iter_mut() {
        take_markers(f);
    }
    purity::pure_functions(&copy)
}

/// The ref-parameter rewrite may put its own statements first, so the
/// markers are searched for, not assumed at index 0.
fn first_marker(f: &FnDecl) -> bool {
    f.body.stmts.iter().any(|s| marker_of(s).is_some())
}

fn take_markers(f: &mut FnDecl) -> (Vec<Expr>, Vec<Expr>) {
    let (mut requires, mut ensures) = (Vec::new(), Vec::new());
    f.body.stmts.retain(|s| match marker_of(s) {
        Some((parse::REQUIRES, c)) => {
            requires.push(c.clone());
            false
        }
        Some((_, c)) => {
            ensures.push(c.clone());
            false
        }
        None => true,
    });
    (requires, ensures)
}

/// Replaces `result` and `old(e)`; every `old` becomes a `let` before the call.
fn rewrite_post(c: &mut Expr, b: &mut Builder, olds: &mut Vec<Stmt>) {
    match &mut c.kind {
        ExprKind::Ident(n) if n == "result" => *n = RESULT.to_string(),
        ExprKind::Call(n, args, _) if n == "old" && args.len() == 1 => {
            let name = format!("__old{}", c.id);
            let init = args.remove(0);
            olds.push(Stmt::Let { name: name.clone(), mutable: false, ty: None, init, span: c.span });
            c.kind = ExprKind::Ident(name);
            return;
        }
        _ => {}
    }
    crate::ast::walk::children_mut(c, &mut |x| rewrite_post(x, b, olds));
}

fn internal(f: &FnDecl, name: String, stmts: Vec<Stmt>) -> FnDecl {
    let body = Block { stmts, span: f.body.span, end: f.body.end };
    let mut out = FnDecl { name, body, ..f.clone() };
    out.attrs.retain(|a| a.name != "export_c" && a.name != "test" && a.name != "no_panic");
    out
}

fn split_one(prog: &mut Program, i: usize, requires: Vec<Expr>, ensures: Vec<Expr>, b: &mut Builder, table: &mut Table) {
    let original = prog.funcs[i].clone();
    let name = original.name.clone();
    let body_name = format!("{name}__impl");
    let entry = if ensures.is_empty() { body_name.clone() } else { format!("{name}__post") };
    let returns = original.ret.as_ref().is_some_and(|t| !is_void(t));

    let mut body = original.clone();
    body.name = body_name.clone();
    body.attrs.retain(|a| a.name != "export_c" && a.name != "test");

    let mut posts = Vec::new();
    let mut shown = ensures.clone();
    if !ensures.is_empty() {
        let (mut olds, mut checks) = (Vec::new(), Vec::new());
        for (c, source) in shown.iter_mut().zip(&ensures) {
            rewrite_post(c, b, &mut olds);
            let message = format!("panic: contract violated: ensures {} of '{name}'", text::show(source));
            let (check, stmt) = b.check(c, message);
            checks.push(stmt);
            posts.push(Post { check, cond: c.clone() });
        }
        let call = b.forward(&original, &body_name);
        let mut stmts = olds;
        if returns {
            stmts.push(Stmt::Let { name: RESULT.to_string(), mutable: false, ty: original.ret.clone(), init: call, span: original.span });
            stmts.extend(checks);
            let value = Some(b.ident(original.span, RESULT));
            stmts.push(Stmt::Return { value, span: original.span });
        } else {
            stmts.push(Stmt::Expr(call));
            stmts.extend(checks);
        }
        let post = internal(&original, entry.clone(), stmts);
        table.wrappers.insert(entry.clone());
        prog.funcs.push(post);
    }

    let mut stmts = Vec::new();
    for c in &requires {
        let at = format!("{}:{}", c.span.line, c.span.col);
        let message = format!("panic: contract violated: requires {} of '{name}' (declared at {at})", text::show(c));
        stmts.push(b.check(c, message).1);
    }
    let call = b.forward(&original, &entry);
    stmts.push(if returns { Stmt::Return { value: Some(call), span: original.span } } else { Stmt::Expr(call) });
    let body_block = Block { stmts, span: original.body.span, end: original.body.end };
    prog.funcs[i].body = body_block;
    prog.funcs[i].attrs.retain(|a| a.name != "no_panic" && a.name != "unchecked");

    table.wrappers.insert(name.clone());
    table.bodies.insert(body_name.clone(), name.clone());
    if table.no_panic.remove(&name) {
        table.no_panic.insert(body_name.clone());
    }
    if table.pure.contains(&name) {
        table.pure.insert(body_name.clone());
        table.pure.insert(entry.clone());
    }
    table.posts.insert(body_name, posts);
    let params = original.params.iter().map(|p| p.name.clone()).collect();
    // The conditions of the checks, not the parser's copies: only those get types.
    let typed = |prefix: &[Stmt]| prefix.iter().filter_map(check_cond).cloned().collect::<Vec<_>>();
    let requires = typed(&prog.funcs[i].body.stmts);
    let ensures = table.posts[&body.name].iter().map(|p| p.cond.clone()).collect();
    table.contracts.insert(name, Contract { params, requires, ensures, unchecked_entry: entry });
    prog.funcs.push(body);
}

pub(super) fn check_cond(s: &Stmt) -> Option<&Expr> {
    let Stmt::Expr(e) = s else { return None };
    match &e.kind {
        ExprKind::Call(n, args, _) if n == CHECK => args.first(),
        _ => None,
    }
}

fn is_void(t: &TypeExpr) -> bool {
    matches!(t, TypeExpr::Named(n, _) if n == "void")
}

/// Removes entries nobody calls any more, so that a fully proven program
/// carries no extra code. Public names always stay.
pub(super) fn drop_unused(prog: &mut Program, table: &Table) {
    let mut used: HashSet<String> = HashSet::default();
    for f in &prog.funcs {
        for s in &f.body.stmts {
            mentions(s, &mut used);
        }
    }
    let internal: HashSet<&str> =
        table.contracts.values().map(|c| c.unchecked_entry.as_str()).filter(|e| e.ends_with("__post")).collect();
    prog.funcs.retain(|f| !internal.contains(f.name.as_str()) || used.contains(&f.name));
}

fn mentions(s: &Stmt, out: &mut HashSet<String>) {
    fn expr(e: &Expr, out: &mut HashSet<String>) {
        if let ExprKind::Call(n, _, _) = &e.kind {
            out.insert(n.clone());
        }
        crate::ast::walk::children(e, &mut |c| expr(c, out));
    }
    match s {
        Stmt::Expr(e) | Stmt::Let { init: e, .. } | Stmt::Return { value: Some(e), .. } => expr(e, out),
        _ => {}
    }
}

pub(super) fn strip_deref(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Unary(UnOp::Deref | UnOp::AddrOf | UnOp::InoutOf, a) => strip_deref(a),
        _ => e,
    }
}
