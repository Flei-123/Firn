// SPDX-License-Identifier: MPL-2.0
//! `Ok(..)` and `Err(..)` in patterns. An error union is matched through its
//! view (`declare.rs`): `Ok` with tag 0 beside the variants of the set, so
//! `Err(p)` is `p` applied to those variants.
//!
//! Twin: lib/firnc1/errpat.fi.

use super::{set_type, union_of};
use crate::match_pattern::Pattern;
use crate::sema_match::EnumDef;
use crate::types::Type;

pub(crate) const OK: &str = "Ok";
pub(crate) const ERR: &str = "Err";

/// Is `name(..)` in a pattern one of the two result constructors?
pub(crate) fn is_result_ctor(name: &str) -> bool {
    name == OK || name == ERR
}

/// How a constructor reads in a message; the view of a union is named `Set!`.
pub(crate) fn variant_label(def: &str, variant: &str) -> String {
    match def.strip_suffix('!') {
        Some(_) if variant == OK => "Ok(_)".to_string(),
        Some(set) => format!("Err({}::{})", set, variant),
        None => format!("{}::{}", def, variant),
    }
}

/// Rewrites `Err(p)` (and a bare `Ok` of a `()` union) before the pattern is
/// checked against `ty`; anything that is no error union stays as it is.
pub(crate) fn rewrite(pat: &mut Pattern, ty: &Type) {
    let Some(info) = union_of(ty) else { return };
    let Type::Struct(idx) = ty else { return };
    let Some(view) = crate::sema_match::enum_by_struct(*idx) else { return };
    let unit = info.val_ty == Type::Void;
    match pat {
        Pattern::Bind(name, span) if unit && name == OK => *pat = variant(OK, Vec::new(), *span),
        Pattern::Variant { ename: None, vname, subs, .. } if unit && vname == OK => {
            subs.retain(|s| !matches!(s, Pattern::Wild(_)));
        }
        Pattern::Variant { ename: None, vname, subs, .. } if vname == ERR && subs.len() == 1 => {
            let inner = subs.remove(0);
            *pat = lift(inner, &view, &info.set);
        }
        _ => {}
    }
}

/// `Err(e)` binds the error itself, not the union around it.
pub(crate) fn binding_type(ty: &Type, sub: &Pattern) -> Option<Type> {
    let info = union_of(ty)?;
    let errors_only = sub
        .alternatives()
        .iter()
        .all(|p| matches!(p, Pattern::Variant { vname, .. } if vname != OK));
    errors_only.then(|| set_type(&info.set)).flatten()
}

fn variant(name: &str, subs: Vec<Pattern>, span: crate::diag::Span) -> Pattern {
    Pattern::Variant { ename: None, vname: name.to_string(), subs, span }
}

/// A pattern of the error set as a pattern of the union.
fn lift(inner: Pattern, view: &EnumDef, set: &str) -> Pattern {
    match inner {
        Pattern::Wild(span) => any_error(view, span),
        Pattern::Bind(name, span) => {
            Pattern::At { name, sub: Box::new(any_error(view, span)), span }
        }
        Pattern::At { name, sub, span } => {
            Pattern::At { name, sub: Box::new(lift(*sub, view, set)), span }
        }
        Pattern::Variant { ename, vname, subs, span } if ename.as_deref().unwrap_or(set) == set => {
            variant(&vname, subs, span)
        }
        Pattern::Or(alts, span) => {
            let mut flat = Vec::new();
            for alt in alts {
                match lift(alt, view, set) {
                    Pattern::Or(more, _) => flat.extend(more),
                    one => flat.push(one),
                }
            }
            Pattern::Or(flat, span)
        }
        // a foreign set or a literal: the type check of the pattern reports it
        other => other,
    }
}

/// Every error variant with any payload.
fn any_error(view: &EnumDef, span: crate::diag::Span) -> Pattern {
    let mut all: Vec<Pattern> = view
        .variants
        .iter()
        .filter(|v| v.tag != 0)
        .map(|v| variant(&v.name, vec![Pattern::Wild(span); v.fields.len()], span))
        .collect();
    match all.len() {
        1 => all.remove(0),
        _ => Pattern::Or(all, span),
    }
}
