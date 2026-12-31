use crate::ast::{Expr, ExprKind, UnOp};

/// Segment for "an element or the target of", as in `names.[]`.
pub(super) const ELEMENT: &str = ".[]";

/// The variable a place starts at, and whether a pointer is followed on the way.
pub(super) fn place_root(e: &Expr) -> Option<(&str, bool)> {
    match &e.kind {
        ExprKind::Ident(n) => Some((n.as_str(), false)),
        ExprKind::Field(b, ..) | ExprKind::Index(b, _) => place_root(b),
        ExprKind::Unary(UnOp::Deref, b) => place_root(b).map(|(n, _)| (n, true)),
        _ => None,
    }
}

/// `(*w).buf` and `w.buf` name the same place, so a dereference adds nothing.
/// An index has no path: which element it means is not known here.
pub(super) fn place_path(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Ident(n) => Some(n.clone()),
        ExprKind::Field(b, f, _) => place_path(b).map(|p| format!("{p}.{f}")),
        ExprKind::Unary(UnOp::Deref, b) => place_path(b),
        _ => None,
    }
}

/// Like `place_path`, but every index stands for "some element".
pub(super) fn element_path(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Index(b, _) => element_path(b).map(|p| format!("{p}{ELEMENT}")),
        ExprKind::Field(b, f, _) => element_path(b).map(|p| format!("{p}.{f}")),
        ExprKind::Unary(UnOp::Deref, b) => element_path(b),
        _ => place_path(e),
    }
}

/// The place whose buffer an argument hands over: `&x`, `inout x`, a pointer
/// variable or a receiver. An element counts: what looks into the buffer of
/// "some element" ends when any of them is freed or grown.
pub(super) fn arg_path(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => element_path(inner),
        ExprKind::Cast(inner, _) => arg_path(inner),
        _ => element_path(e),
    }
}

pub(super) fn root_of(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}

/// `a.b.c` -> `a.b.c`, `a.b`, `a`: longest first.
pub(super) fn prefixes(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |p| p.rfind('.').map(|at| &p[..at]))
}

/// Is `inner` the place `outer` or a part of it?
pub(super) fn covers(outer: &str, inner: &str) -> bool {
    match inner.strip_prefix(outer) {
        Some(rest) => rest.is_empty() || rest.starts_with('.'),
        None => false,
    }
}
