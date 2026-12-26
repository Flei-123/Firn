//! `f(&[1, 2, 3])`, `f(&Point { x: 1 })`: an array or struct literal borrowed for a call.
//! The lowering already gives a literal a stack slot when its address is wanted; only
//! call arguments may ask, so the expression itself cannot store or return the reference.

use crate::ast::{Expr, ExprKind, UnOp};
use crate::sema::Checker;
use crate::types::Type;

fn is_literal(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::ArrayLit(_) | ExprKind::ArrayRepeat(..) | ExprKind::StructLit(..))
}

/// The type of the argument `a` if it borrows a literal and `param` is a reference.
pub(crate) fn check_argument(c: &mut Checker, a: &Expr, param: &Type) -> Option<Type> {
    let ExprKind::Unary(UnOp::AddrOf, lit) = &a.kind else { return None };
    let Type::Ptr { inner, .. } = param else { return None };
    if !is_literal(lit) {
        return None;
    }
    let found = c.expr(lit, Some(inner));
    let ty = if found.is_error() { Type::Error } else { Type::ptr(found, true) };
    c.record(a.id, ty.clone());
    Some(ty)
}
