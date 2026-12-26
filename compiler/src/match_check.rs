// SPDX-License-Identifier: MPL-2.0
//! Type check of one pattern. It declares the bindings and leaves the pattern
//! in the canonical form coverage and lowering know: constants are literals,
//! tuple and struct patterns are constructors with one sub-pattern per field.
//!
//! Twin: the `pattern_check` functions of lib/firnc1.

use crate::diag::Span;
use crate::match_pattern::{Pattern, NONE, PLAIN, SOME};
use crate::match_shape::shape_for;
use crate::sema::Checker;
use crate::sema_match::EnumDef;
use crate::types::Type;

/// Checks `pat` against a value of type `ty`.
pub(crate) fn check(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    crate::errors::pattern::rewrite(pat, ty);
    resolve_name(ck, pat, ty);
    match pat {
        Pattern::Wild(_) | Pattern::Const(..) => {}
        Pattern::Bind(name, span) => {
            ck.declare_var(name, ty.clone(), false, *span);
        }
        Pattern::At { name, sub, span } => {
            let bound = crate::errors::pattern::binding_type(ty, sub).unwrap_or_else(|| ty.clone());
            ck.declare_var(name, bound, false, *span);
            check(ck, sub, ty);
        }
        Pattern::Or(alts, _) => alternatives(ck, alts, ty),
        Pattern::Bool(_, span) => {
            if !matches!(ty, Type::Bool | Type::Error) {
                let msg = format!("pattern 'true'/'false' does not fit the type {}", ck.tcx.name_of(ty));
                ck.dg.error(*span, msg);
            }
        }
        Pattern::Int(v, span) => number(ck, *v, ty, *span),
        Pattern::Range { lo, hi, span, .. } => range(ck, (*lo, *hi), ty, *span),
        Pattern::Text(_, span) => text(ck, ty, *span),
        Pattern::Tuple(..) => tuple(ck, pat, ty),
        Pattern::Seq { .. } => crate::match_seq::check(ck, pat, ty),
        Pattern::Struct { .. } => structure(ck, pat, ty),
        Pattern::Variant { .. } => variant(ck, pat, ty),
    }
}

/// A bare name is a constant (as in Rust), `None` of an option, or a binding;
/// a qualified name must be a constant.
fn resolve_name(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    let (name, span, qualified) = match pat {
        Pattern::Bind(name, span) => (name.clone(), *span, false),
        Pattern::Const(name, span) => (name.clone(), *span, true),
        _ => return,
    };
    if let Some((const_ty, v)) = ck.consts.get(name.as_str()) {
        *pat = if matches!(const_ty, Type::Bool) { Pattern::Bool(*v != 0, span) } else { Pattern::Int(*v, span) };
        return;
    }
    if qualified {
        ck.dg.error_note(
            span,
            format!("'{}' in a pattern is not an integer or bool constant", name),
            "a qualified name in a pattern must name a `const`",
        );
        *pat = Pattern::Wild(span);
    } else if name == NONE && shape_for(&ck.tcx, ty, NONE).is_some_and(|d| d.variant(NONE).is_some()) {
        *pat = Pattern::Variant { ename: None, vname: name, subs: Vec::new(), span };
    }
}

fn alternatives(ck: &mut Checker, alts: &mut [Pattern], ty: &Type) {
    if let Some(bound) = alts.iter().find_map(Pattern::binds) {
        ck.dg.error_note(
            bound,
            "an alternative of a '|' pattern must not bind a name",
            "use '_' here, or write the alternatives as separate arms",
        );
        return;
    }
    for alt in alts {
        check(ck, alt, ty);
    }
}

fn number(ck: &mut Checker, v: i128, ty: &Type, span: Span) {
    if !ty.is_concrete_int() && *ty != Type::Char && !ty.is_error() {
        let msg = format!("number pattern does not fit the type {}", ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
    } else if !fits(v, ty) {
        let msg = format!("number {} does not fit into the type {}", v, ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
    }
}

fn range(ck: &mut Checker, bounds: (i128, i128), ty: &Type, span: Span) {
    if !ty.is_concrete_int() && *ty != Type::Char && !ty.is_error() {
        let msg = format!("range pattern does not fit the type {}", ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
    } else if !fits(bounds.0, ty) || !fits(bounds.1, ty) {
        let msg = format!("the range bounds do not fit into the type {}", ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
    }
}

fn fits(v: i128, t: &Type) -> bool {
    let (lo, hi): (i128, i128) = match t {
        Type::I8 => (-128, 127),
        Type::I16 => (-32768, 32767),
        Type::I32 => (-2147483648, 2147483647),
        Type::I64 | Type::Isize => (i64::MIN as i128, i64::MAX as i128),
        Type::U8 => (0, 255),
        Type::U16 => (0, 65535),
        Type::U32 => (0, 4294967295),
        Type::Char => (0, 0x10FFFF),
        Type::U64 | Type::Usize => (0, u64::MAX as i128),
        _ => return true,
    };
    v >= lo && v <= hi
}

fn text(ck: &mut Checker, ty: &Type, span: Span) {
    if ty.is_error() {
        return;
    }
    if !crate::strtype::is_str_like(ty) {
        let msg = format!("text pattern does not fit the type {}", ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
        return;
    }
    crate::strtype::need(ck, crate::strtype::FN_EQ, "match", span);
}

/// After an error the names are still declared, or every use of them is a second error.
fn declare_anyway(ck: &mut Checker, subs: &mut [Pattern]) {
    for sub in subs {
        check(ck, sub, &Type::Error);
    }
}

fn tuple(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    let Pattern::Tuple(subs, span) = pat else { return };
    let span = *span;
    let mut subs = std::mem::take(subs);
    let fields = crate::value_eq::tuple_fields(&ck.tcx, ty).map(|(_, f)| f);
    let Some(fields) = fields else {
        if !ty.is_error() {
            let msg = format!("tuple pattern does not fit the type {}", ck.tcx.name_of(ty));
            ck.dg.error(span, msg);
        }
        declare_anyway(ck, &mut subs);
        return;
    };
    if subs.len() != fields.len() {
        let message = format!("the tuple has {} elements, the pattern has {}", fields.len(), subs.len());
        ck.dg.error(span, message);
    }
    for (sub, field) in subs.iter_mut().zip(&fields) {
        check(ck, sub, &field.1);
    }
    *pat = Pattern::Variant { ename: None, vname: PLAIN.to_string(), subs, span };
}

/// Is `decl` the struct written as `name` (or an instance of that generic struct)?
fn names_struct(decl: &str, name: &str) -> bool {
    decl == name || decl.strip_prefix(name).is_some_and(|rest| rest.starts_with("__"))
}

fn structure(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    let Pattern::Struct { name, fields: written, rest, span } = pat else { return };
    let (name, span, rest) = (name.clone(), *span, *rest);
    let mut written = std::mem::take(written);
    let decl = match ty {
        Type::Struct(i) => ck.tcx.structs.get(*i).filter(|d| names_struct(&d.name, &name)),
        _ => None,
    };
    let Some(decl) = decl else {
        if !ty.is_error() {
            let msg = format!("pattern of the struct '{}' does not fit the type {}", name, ck.tcx.name_of(ty));
            ck.dg.error(span, msg);
        }
        written.iter_mut().for_each(|f| check(ck, &mut f.1, &Type::Error));
        return;
    };
    let declared: Vec<(String, Type)> = decl.fields.iter().map(|f| (f.name.clone(), f.ty.clone())).collect();
    let mut subs: Vec<Option<Pattern>> = vec![None; declared.len()];
    for (field, mut sub) in written {
        let at = sub.span();
        match declared.iter().position(|d| d.0 == field) {
            Some(i) if subs[i].is_none() => {
                check(ck, &mut sub, &declared[i].1);
                subs[i] = Some(sub);
                continue;
            }
            Some(_) => ck.dg.error(at, format!("field '{}' appears twice in the pattern", field)),
            None => ck.dg.error(at, format!("struct '{}' has no field '{}'", name, field)),
        }
        check(ck, &mut sub, &Type::Error);
    }
    let missing = declared.iter().zip(&subs).find(|(_, sub)| sub.is_none());
    if let (Some(((field, _), _)), false) = (missing, rest) {
        ck.dg.error_note(
            span,
            format!("the pattern of '{}' does not mention the field '{}'", name, field),
            "add it, or end the pattern with '..'",
        );
    }
    let subs = subs.into_iter().map(|s| s.unwrap_or(Pattern::Wild(span))).collect();
    *pat = Pattern::Variant { ename: None, vname: PLAIN.to_string(), subs, span };
}

/// The constructors of the pattern: a named enum, or the view of the type itself.
fn constructors(ck: &mut Checker, ename: Option<&str>, vname: &str, ty: &Type, span: Span) -> Option<EnumDef> {
    let Some(name) = ename else {
        let def = shape_for(&ck.tcx, ty, vname);
        if def.is_none() && !ty.is_error() {
            let msg = format!("pattern '{}' does not fit the type {}", vname, ck.tcx.name_of(ty));
            ck.dg.error(span, msg);
        }
        return def;
    };
    let def = crate::sema_match::enum_for_pattern(name, ty);
    if def.is_none() {
        ck.dg.error(span, format!("unknown enum '{}'", name));
    }
    def
}

fn variant(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    let Pattern::Variant { ename, vname, subs, span } = pat else { return };
    let (ename, vname, span) = (ename.clone(), vname.clone(), *span);
    let Some(def) = constructors(ck, ename.as_deref(), &vname, ty, span) else {
        return declare_anyway(ck, subs);
    };
    if !ty.is_error() && *ty != Type::Struct(def.struct_idx) {
        let msg = format!("pattern of the enum '{}' does not fit the type {}", def.name, ck.tcx.name_of(ty));
        ck.dg.error(span, msg);
        return declare_anyway(ck, subs);
    }
    let Some(v) = def.variant(&vname) else {
        ck.dg.error_note(
            span,
            format!("enum '{}' has no variant '{}'", def.name, vname),
            format!("known are: {}", crate::sema_match::variant_list(&def)),
        );
        return declare_anyway(ck, subs);
    };
    if subs.len() != v.fields.len() {
        let written = if ename.is_some() { format!("{}::{}", def.name, vname) } else if vname == SOME { SOME.to_string() } else { vname.clone() };
        let msg = format!("pattern '{}' expects {} subpatterns, found {}", written, v.fields.len(), subs.len());
        ck.dg.error(span, msg);
    }
    for (sub, field) in subs.iter_mut().zip(&v.fields) {
        check(ck, sub, field);
    }
}
