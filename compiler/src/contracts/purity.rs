// SPDX-License-Identifier: MPL-2.0
//! Which functions have no effect a fact could die from, and which
//! expressions may stand in a condition.

use crate::ast::{Expr, ExprKind, FnDecl, Program, Stmt, UnOp};
use crate::fx::HashSet;

/// Methods of `Vec`, `str` and arrays that only read. The receiver type is
/// checked where it matters (`walk_call.rs`).
pub(super) const READING_METHODS: [&str; 4] = ["method len", "method is_empty", "method get", "method cap"];

/// Greatest set of functions that only compute: start with everything that
/// has a body and remove until nothing changes.
pub(super) fn pure_functions(prog: &Program) -> HashSet<String> {
    let mut pure: HashSet<String> =
        prog.funcs.iter().filter(|f| f.extern_info.is_none()).map(|f| f.name.clone()).collect();
    loop {
        // A call `x.m()` may reach any `..__m`; the type is not known yet.
        let blocked: HashSet<String> = prog
            .funcs
            .iter()
            .filter(|f| !pure.contains(&f.name))
            .filter_map(|f| f.name.rsplit_once("__").map(|(_, m)| format!("method {m}")))
            .collect();
        let allowed: HashSet<String> = READING_METHODS
            .iter()
            .filter(|m| !blocked.contains(**m))
            .map(|m| m.to_string())
            .chain(pure.iter().cloned())
            .collect();
        let impure: Vec<String> = prog
            .funcs
            .iter()
            .filter(|f| pure.contains(&f.name) && !body_is_pure(f, &allowed))
            .map(|f| f.name.clone())
            .collect();
        if impure.is_empty() {
            return pure;
        }
        for name in impure {
            pure.remove(&name);
        }
    }
}

fn body_is_pure(f: &FnDecl, pure: &HashSet<String>) -> bool {
    let mut locals: HashSet<&str> = HashSet::default();
    f.body.stmts.iter().all(|s| stmt_is_pure(s, pure, &mut locals))
}

fn stmt_is_pure<'a>(s: &'a Stmt, pure: &HashSet<String>, locals: &mut HashSet<&'a str>) -> bool {
    let all = |b: &'a [Stmt], locals: &mut HashSet<&'a str>| b.iter().all(|s| stmt_is_pure(s, pure, locals));
    match s {
        Stmt::Let { name, init, .. } => {
            locals.insert(name);
            is_pure_expr(init, pure)
        }
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            is_local(target, locals) && is_pure_expr(value, pure)
        }
        Stmt::Step { target, .. } => is_local(target, locals),
        Stmt::Expr(e) => is_pure_expr(e, pure),
        Stmt::Return { value, .. } => value.as_ref().map_or(true, |v| is_pure_expr(v, pure)),
        Stmt::If { cond, then, els, .. } => {
            is_pure_expr(cond, pure)
                && all(&then.stmts, locals)
                && els.as_ref().map_or(true, |e| stmt_is_pure(e, pure, locals))
        }
        Stmt::While { cond, body, .. } => is_pure_expr(cond, pure) && all(&body.stmts, locals),
        Stmt::For { start, end, body, name, .. } => {
            locals.insert(name);
            is_pure_expr(start, pure) && is_pure_expr(end, pure) && all(&body.stmts, locals)
        }
        Stmt::Block(b) => all(&b.stmts, locals),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => true,
        Stmt::Defer(..) => false,
    }
}

fn is_local(target: &Expr, locals: &HashSet<&str>) -> bool {
    matches!(&target.kind, ExprKind::Ident(n) if locals.contains(n.as_str()))
}

/// May `e` stand in a condition? The receiver type of a reading method is
/// checked again by the walk.
pub(super) fn is_pure_condition(e: &Expr, pure: &HashSet<String>) -> bool {
    let mut names = pure.clone();
    names.extend(READING_METHODS.iter().map(|m| m.to_string()));
    is_pure_expr(e, &names)
}

fn is_pure_expr(e: &Expr, pure: &HashSet<String>) -> bool {
    match &e.kind {
        ExprKind::Lambda(_) | ExprKind::Syscall(_) => return false,
        ExprKind::Unary(UnOp::InoutOf, _) => return false,
        ExprKind::Call(name, _, _) => {
            if !pure.contains(name) {
                return false;
            }
        }
        _ => {}
    }
    let mut ok = true;
    crate::ast::walk::children(e, &mut |c| ok &= is_pure_expr(c, pure));
    ok
}
