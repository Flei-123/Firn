//! A method with `*mut self` / `inout self` writes to its receiver, so the
//! receiver has to be a place that may be written (r1665).

use crate::ast::{Expr, ExprKind, UnOp};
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

/// Is the place `e` reached through a `&T`? A raw or collected pointer on the way grants writes.
fn behind_reference(ck: &Checker, e: &Expr) -> bool {
    if matches!(&e.kind, ExprKind::Ident(n) if ck.lookup_var(n).is_some_and(|v| v.read_only)) {
        return true;
    }
    match ck.expr_types.get(e.id as usize) {
        Some(Type::Ptr { reference, .. }) => *reference,
        _ => match &e.kind {
            ExprKind::Field(b, ..) | ExprKind::Index(b, _) | ExprKind::Unary(UnOp::Deref, b) => behind_reference(ck, b),
            _ => false,
        },
    }
}

pub(crate) fn check(ck: &mut Checker, recv: &Expr, recv_ty: &Type, sig: &FnSig, display: &str) {
    let writes = matches!(sig.params.first(), Some(Type::Ptr { mutable: true, .. }));
    if !writes || display.ends_with(".drop") {
        return;
    }
    if behind_reference(ck, recv) {
        let msg = format!("'{display}' changes its receiver, but it is reached through a read-only '&' reference");
        ck.dg.error(recv.span, msg);
        return;
    }
    if recv_ty.is_ptr() {
        return;
    }
    let Some(name) = fixed_root(ck, recv) else { return };
    let msg = format!("'{display}' changes its receiver, but '{name}' is bound with 'let' and cannot be modified");
    ck.dg.error(recv.span, msg);
}
