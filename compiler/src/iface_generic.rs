// SPDX-License-Identifier: MPL-2.0
//! Generic methods in interfaces: `fn conv[U](*self, f: fn(i32) -> U) -> U`.
//!
//! generic_method.rs instantiates them per call, so an implementation has no checked signature
//! and no entry in the method table. The contract between `interface` and `impl` is therefore
//! compared on the written types: own parameters by position, `Self` as the implementing type.

use crate::ast::{FnDecl, TypeExpr};
use crate::diag::Span;
use crate::sema::Checker;
use crate::sema_generic::{self as generic, FnTemplate, TyParam};

/// The head of a generic interface method (receiver not included in `params`).
pub(crate) struct Head<'a> {
    pub(crate) own: &'a [TyParam],
    pub(crate) params: &'a [TypeExpr],
    pub(crate) ret: &'a Option<TypeExpr>,
}

/// The generic method `ty.method` as some `impl` block declared it.
pub(crate) fn template_of(ty: &str, method: &str, at: Span) -> Option<FnTemplate> {
    // an instance of a generic type gets the method from the block of the type
    let base = generic::instantiation(ty).map(|i| i.base);
    let ty = base.as_deref().unwrap_or(ty);
    let full = crate::impls::fn_name(ty, method);
    let mut found: Vec<FnTemplate> = generic::generic_method_keys(method)
        .into_iter()
        .filter_map(|key| generic::fn_template(&key))
        .filter(|t| t.decl.name == full)
        .collect();
    // two modules may both declare a type of this name
    let here = found.iter().position(|t| t.decl.span.file == at.file).unwrap_or(0);
    (!found.is_empty()).then(|| found.swap_remove(here))
}

/// Does the implementation keep what the interface promises? Reports the difference.
pub(crate) fn check(ck: &mut Checker, iface: &str, ty: &str, method: &str, head: &Head, expected: &str, at: Span) -> bool {
    let base = generic::instantiation(ty).map(|i| i.base);
    let ty = base.as_deref().unwrap_or(ty);
    let problem = match template_of(ty, method, at) {
        Some(tpl) => difference(&tpl, iface, ty, head),
        None => Some(format!("'{}' does not implement the method '{}.{}'", ty, iface, method)),
    };
    let Some(problem) = problem else { return true };
    ck.dg.error_note(at, problem, format!("'{}' is expected in the block", expected));
    false
}

fn difference(tpl: &FnTemplate, iface: &str, ty: &str, head: &Head) -> Option<String> {
    let name = tpl.decl.name.replace(crate::impls::SEP, ".");
    let own = own_params(tpl);
    let names = Names { iface: head.own, own: &own, ty };
    if own.len() != head.own.len() || !fits_head(&tpl.decl, head, &names) {
        return Some(format!("the signature of '{}' does not fit the interface '{}'", name, iface));
    }
    None
}

/// The parameters the receiver type does not settle (the others belong to the `impl` head).
fn own_params(tpl: &FnTemplate) -> Vec<TyParam> {
    let receiver = tpl.decl.params.first().map(|p| &p.ty);
    tpl.params
        .iter()
        .filter(|p| !receiver.is_some_and(|r| crate::generic_method::mentions(r, &p.name)))
        .cloned()
        .collect()
}

fn fits_head(decl: &FnDecl, head: &Head, names: &Names) -> bool {
    let Some((receiver, params)) = decl.params.split_first() else { return false };
    matches!(&receiver.ty, TypeExpr::Ptr { inner, .. } if names.same(&self_type(receiver.ty.span()), inner))
        && params.len() == head.params.len()
        && head.params.iter().zip(params).all(|(want, have)| names.same(want, &have.ty))
        && match (head.ret, &decl.ret) {
            (Some(want), Some(have)) => names.same(want, have),
            (want, have) => want.is_none() && have.is_none(),
        }
}

fn self_type(at: Span) -> TypeExpr {
    TypeExpr::Named(crate::iface::SELF_TYPE.to_string(), at)
}

struct Names<'a> {
    iface: &'a [TyParam],
    own: &'a [TyParam],
    ty: &'a str,
}

impl Names<'_> {
    /// `want` is written in the interface, `have` in the implementation.
    fn same(&self, want: &TypeExpr, have: &TypeExpr) -> bool {
        match (want, have) {
            (TypeExpr::Named(w, _), _) => self.same_named(w, have),
            (TypeExpr::Ptr { inner: a, .. }, TypeExpr::Ptr { inner: b, .. }) => self.same(a, b),
            (TypeExpr::Array { elem: a, len: la, .. }, TypeExpr::Array { elem: b, len: lb, .. }) => {
                la == lb && self.same(a, b)
            }
            (TypeExpr::Fn { params: pa, ret: ra, .. }, TypeExpr::Fn { params: pb, ret: rb, .. }) => {
                self.all(pa, pb)
                    && match (ra, rb) {
                        (Some(a), Some(b)) => self.same(a, b),
                        (a, b) => a.is_none() && b.is_none(),
                    }
            }
            (TypeExpr::Tuple(a, _), TypeExpr::Tuple(b, _)) => self.all(a, b),
            _ => false,
        }
    }

    fn all(&self, want: &[TypeExpr], have: &[TypeExpr]) -> bool {
        want.len() == have.len() && want.iter().zip(have).all(|(a, b)| self.same(a, b))
    }

    fn same_named(&self, want: &str, have: &TypeExpr) -> bool {
        if let Some(assoc) = want.strip_prefix("Self::") {
            return crate::assoc::lookup(self.ty, assoc).is_some_and(|t| {
                generic::type_tag(&t) == generic::type_tag(have)
            });
        }
        let TypeExpr::Named(h, _) = have else {
            return false;
        };
        if let Some(i) = self.iface.iter().position(|p| p.name == want) {
            return self.own.get(i).is_some_and(|p| &p.name == h);
        }
        if want == crate::iface::SELF_TYPE {
            return h == self.ty || h == want || generic::instantiation(h).is_some_and(|i| i.base == self.ty);
        }
        match (generic::instantiation(want), generic::instantiation(h)) {
            (Some(a), Some(b)) => a.base == b.base && self.all(&a.args, &b.args),
            _ => crate::types::canon_name(want) == crate::types::canon_name(h),
        }
    }
}
