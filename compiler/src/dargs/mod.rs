// SPDX-License-Identifier: MPL-2.0
//! **r664 -- default and named arguments** (`docs/DEFAULT-ARGS.md`).
//!
//! ```text
//! fn connect(host: str, port: i32 = 80, tls: bool = false) -> i32 { .. }
//! connect("a")                 // port = 80, tls = false
//! connect("a", tls: true)      // named, skips port
//! connect(port: 1, host: "a")  // all named, any order
//! ```
//!
//! The parser records `Param.default` and `ExprKind::Named`; this pass runs
//! after the module merge and the monomorphization (every callee has its
//! final name then) and BEFORE the type checker. It turns every call into a
//! plain positional one: named arguments are put in parameter order, the
//! missing tail is filled with a copy of the default (fresh `ExprId`s).
//! Sema, lowering, the optimiser and the backends never see any of it.
//!
//! Instances that only exist later (`lambda::apply`) get their bodies rewritten
//! by `apply_new`; calls of methods with their own type parameters are bound by
//! `bind_method` once the receiver type is known.
//!
//! Evaluation order: arguments are evaluated in PARAMETER order, not in the
//! order they are written (the call is rewritten to positional form).

mod bind;
mod call;
mod sigs;
mod walk;

use crate::ast::*;
use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};
use sigs::{Sig, Table};

struct Cx<'a> {
    table: &'a Table,
    next: u32,
    dg: &'a mut Diags,
    /// r705: the ambiguous method calls (receiver `ExprId`), left as written
    /// by the first run.
    pending: Vec<ExprId>,
    /// r705: second run -- only the `late_set` calls are rewritten, with the
    /// function the type checker resolved for each (receiver `ExprId` -> fn).
    late: Option<&'a HashMap<ExprId, String>>,
    late_set: HashSet<ExprId>,
    /// no further late run: what is still open is an error
    last: bool,
}

/// Rewrites every call of `prog` in place. Yields the receiver ids of the
/// method calls that could not be settled without the receiver type (r705);
/// `apply_late` finishes those once the type checker has told which method
/// each one reaches.
pub fn apply(prog: &mut Program, dg: &mut Diags) -> Vec<ExprId> {
    check_defaults(prog, dg);
    let table = Table::of(prog);
    let mut cx = Cx::new(&table, prog.expr_count, dg);
    for f in prog.funcs.iter_mut() {
        walk::block(&mut cx, &mut f.body);
    }
    for c in prog.consts.iter_mut() {
        walk::expr(&mut cx, &mut c.value);
    }
    for s in prog.statics.iter_mut() {
        walk::expr(&mut cx, &mut s.value);
    }
    prog.expr_count = cx.next;
    cx.pending
}

/// r705: second run for the calls `apply` left. `resolved` maps the receiver
/// id of a method call to the function it reaches (from `impls::log_take`).
/// Yields the calls still open (a call inside the arguments of another one is
/// only seen by the type checker once the outer call is positional: the
/// caller repeats until nothing is left or nothing changes). `last` reports
/// the open ones as errors instead.
pub fn apply_late(prog: &mut Program, dg: &mut Diags, pending: &[ExprId], resolved: &HashMap<ExprId, String>, last: bool) -> Vec<ExprId> {
    let table = Table::of(prog);
    let mut cx = Cx::new(&table, prog.expr_count, dg);
    cx.late = Some(resolved);
    cx.late_set = pending.iter().copied().collect();
    cx.last = last;
    for f in prog.funcs.iter_mut() {
        walk::block(&mut cx, &mut f.body);
    }
    for c in prog.consts.iter_mut() {
        walk::expr(&mut cx, &mut c.value);
    }
    for s in prog.statics.iter_mut() {
        walk::expr(&mut cx, &mut s.value);
    }
    prog.expr_count = cx.next;
    cx.pending
}

/// The bodies of the functions from number `from` on (instances expanded after
/// `apply` ran).
pub(crate) fn apply_new(prog: &mut Program, dg: &mut Diags, from: usize) {
    if from >= prog.funcs.len() {
        return;
    }
    let table = Table::of(prog);
    let mut cx = Cx::new(&table, prog.expr_count, dg);
    for f in prog.funcs[from..].iter_mut() {
        walk::block(&mut cx, &mut f.body);
    }
    prog.expr_count = cx.next;
}

/// A call of the generic method `decl`; `args[0]` is the receiver.
pub(crate) fn bind_method(decl: &FnDecl, label: String, args: &mut Vec<Expr>, next: &mut u32, dg: &mut Diags, span: Span) {
    bind::bind(&Sig::of(&decl.params), args, bind::Site { label, span, next, dg });
}

/// Nothing reads the defaults once every call is positional; later dumps must
/// not show them.
pub fn finish(prog: &mut Program) {
    for p in prog.funcs.iter_mut().flat_map(|f| f.params.iter_mut()) {
        p.default = None;
    }
}

fn check_defaults(prog: &Program, dg: &mut Diags) {
    let consts: HashSet<String> = prog.consts.iter().map(|c| c.name.clone()).collect();
    let templates = crate::sema_generic::generic_method_templates();
    let decls = prog.funcs.iter().chain(templates.iter().map(|t| &t.decl));
    for d in decls.flat_map(|f| f.params.iter()).filter_map(|p| p.default.as_ref()) {
        sigs::check_const(d, &consts, dg);
    }
}

impl<'a> Cx<'a> {
    fn new(table: &'a Table, next: u32, dg: &'a mut Diags) -> Cx<'a> {
        Cx { table, next, dg, pending: Vec::new(), late: None, late_set: HashSet::default(), last: false }
    }
}
