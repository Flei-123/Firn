// SPDX-License-Identifier: MPL-2.0
//! The one place that knows the direct sub-expressions of an expression.
//! The body of a closure consists of statements, so walkers handle
//! `ExprKind::Lambda` themselves.

use super::{Expr, ExprKind};

/// Calls `f` on every direct sub-expression.
pub(crate) fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.kind {
        ExprKind::Unary(_, a) | ExprKind::Field(a, _, _) | ExprKind::Named(_, a, _) | ExprKind::Cast(a, _) | ExprKind::Text(_, a) => f(a),
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) | ExprKind::ArrayRepeat(a, b) => {
            f(a);
            f(b);
        }
        ExprKind::Call(_, args, _) | ExprKind::Syscall(args) | ExprKind::ArrayLit(args) => args.iter().for_each(f),
        ExprKind::StructLit(_, fields, _) => fields.iter().for_each(|field| f(&field.1)),
        ExprKind::IfElse(c, a, b) => {
            f(c);
            f(a);
            f(b);
        }
        ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Ident(_) | ExprKind::Lambda(_) => {}
    }
}

/// `children` for passes that rewrite the tree.
pub(crate) fn children_mut(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    match &mut e.kind {
        ExprKind::Unary(_, a) | ExprKind::Field(a, _, _) | ExprKind::Named(_, a, _) | ExprKind::Cast(a, _) | ExprKind::Text(_, a) => f(a),
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) | ExprKind::ArrayRepeat(a, b) => {
            f(a);
            f(b);
        }
        ExprKind::Call(_, args, _) | ExprKind::Syscall(args) | ExprKind::ArrayLit(args) => args.iter_mut().for_each(f),
        ExprKind::StructLit(_, fields, _) => fields.iter_mut().for_each(|field| f(&mut field.1)),
        ExprKind::IfElse(c, a, b) => {
            f(c);
            f(a);
            f(b);
        }
        ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Ident(_) | ExprKind::Lambda(_) => {}
    }
}

/// Every top-level expression of a block and of the blocks nested in it.
pub(crate) fn each_in_block(b: &mut super::Block, f: &mut dyn FnMut(&mut Expr)) {
    for s in b.stmts.iter_mut() {
        each_in_stmt(s, f);
    }
}

fn each_in_stmt(s: &mut super::Stmt, f: &mut dyn FnMut(&mut Expr)) {
    use super::Stmt;
    match s {
        Stmt::Let { init, .. } => f(init),
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            f(target);
            f(value);
        }
        Stmt::Step { target, .. } => f(target),
        Stmt::If { cond, then, els, .. } => {
            f(cond);
            each_in_block(then, f);
            if let Some(e) = els {
                each_in_stmt(e, f);
            }
        }
        Stmt::While { cond, body, .. } => {
            f(cond);
            each_in_block(body, f);
        }
        Stmt::Return { value: Some(v), .. } => f(v),
        Stmt::For { start, end, body, .. } => {
            f(start);
            f(end);
            each_in_block(body, f);
        }
        Stmt::Defer(inner, ..) => each_in_stmt(inner, f),
        Stmt::Expr(e) => f(e),
        Stmt::Block(b) => each_in_block(b, f),
        Stmt::Return { value: None, .. } | Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}
