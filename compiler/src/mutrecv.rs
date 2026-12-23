//! A method with `*mut self` / `inout self` writes to its receiver, so the
//! receiver has to be a place that may be written (r1665).

use crate::ast::{Expr, ExprKind};
use crate::sema::{Checker, FnSig};
use crate::types::Type;

/// The immutable variable the receiver `e` is a part of, if it is one.
fn fixed_root<'e>(ck: &Checker, e: &'e Expr) -> Option<&'e str> {
    match &e.kind {
        ExprKind::Ident(n) => ck.lookup_var(n).filter(|v| !v.mutable && !v.ty.is_ptr()).map(|_| n.as_str()),
        ExprKind::Field(b, ..) if matches!(ck.expr_types.get(b.id as usize), Some(Type::Struct(_))) => fixed_root(ck, b),
        ExprKind::Index(b, _) if matches!(ck.expr_types.get(b.id as usize), Some(Type::Array(..))) => fixed_root(ck, b),
        _ => None,
    }
}

pub(crate) fn check(ck: &mut Checker, recv: &Expr, recv_ty: &Type, sig: &FnSig, display: &str) {
    let writes = matches!(sig.params.first(), Some(Type::Ptr { mutable: true, .. }));
    if !writes || recv_ty.is_ptr() || display.ends_with(".drop") {
        return;
    }
    let Some(name) = fixed_root(ck, recv) else { return };
    let msg = format!("'{display}' changes its receiver, but '{name}' is bound with 'let' and cannot be modified");
    ck.dg.error(recv.span, msg);
}
