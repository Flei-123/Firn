// SPDX-License-Identifier: MPL-2.0
//! The tree walk of the rewrite: every expression reaches `call::call` once.

use super::Cx;
use crate::ast::*;

pub(super) fn block(cx: &mut Cx, b: &mut Block) {
    for s in b.stmts.iter_mut() {
        stmt(cx, s);
    }
}

pub(super) fn stmt(cx: &mut Cx, s: &mut Stmt) {
    match s {
        Stmt::Let { init, .. } => expr(cx, init),
        Stmt::AssignOp { target, value, .. } | Stmt::Assign { target, value, .. } => {
            expr(cx, target);
            expr(cx, value);
        }
        Stmt::Step { target, .. } => expr(cx, target),
        Stmt::If { cond, then, els, .. } => {
            expr(cx, cond);
            block(cx, then);
            if let Some(e) = els {
                stmt(cx, e);
            }
        }
        Stmt::While { cond, body, .. } => {
            expr(cx, cond);
            block(cx, body);
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                expr(cx, v);
            }
        }
        Stmt::For { start, end, body, .. } => {
            expr(cx, start);
            expr(cx, end);
            block(cx, body);
        }
        Stmt::Defer(inner, _, _) => stmt(cx, inner),
        Stmt::Expr(e) => expr(cx, e),
        Stmt::Block(b) => block(cx, b),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

pub(super) fn expr(cx: &mut Cx, e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Float(..)
        | ExprKind::FloatF32(_)
        | ExprKind::Int(_)
        | ExprKind::Bool(_)
        | ExprKind::Ident(_) => {}
        ExprKind::Unary(_, a) | ExprKind::Cast(a, _) | ExprKind::Field(a, _, _) => expr(cx, a),
        ExprKind::Text(_, a) => expr(cx, a),
        ExprKind::Named(_, a, _) => expr(cx, a),
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) | ExprKind::ArrayRepeat(a, b) => {
            expr(cx, a);
            expr(cx, b);
        }
        ExprKind::IfElse(c, a, b) => {
            expr(cx, c);
            expr(cx, a);
            expr(cx, b);
        }
        ExprKind::Syscall(xs) | ExprKind::ArrayLit(xs) => {
            for x in xs.iter_mut() {
                expr(cx, x);
            }
        }
        ExprKind::StructLit(_, fs, _) => {
            for (_, fe, _) in fs.iter_mut() {
                expr(cx, fe);
            }
        }
        ExprKind::Lambda(d) => block(cx, &mut d.body),
        ExprKind::Call(..) => super::call::call(cx, e),
    }
}
