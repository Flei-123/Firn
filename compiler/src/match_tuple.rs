// SPDX-License-Identifier: MPL-2.0
//! Tuple patterns in `match` (r364): `(0, y) => ..`. For coverage, tests and
//! bindings a tuple is treated as an enum with one variant and no tag.
//!
//! Twin: the `tuple_pattern` functions of lib/firnc1.

use crate::diag::Span;
use crate::fir::{BlockId, Val};
use crate::lexer::TokKind;
use crate::lower::Lower;
use crate::parser::Parser;
use crate::sema::Checker;
use crate::sema_match::{EnumDef, Pattern, Subject, VariantDef};
use crate::types::{Type, TypeCtx};

/// Name of the only variant; no source enum can be called like this.
pub(crate) const VARIANT: &str = "()";

/// The enum view of a tuple type, `None` for every other type.
pub(crate) fn shape(tcx: &TypeCtx, t: &Type) -> Option<EnumDef> {
    let (struct_idx, _) = crate::value_eq::tuple_fields(tcx, t)?;
    let decl = tcx.structs.get(struct_idx)?;
    let variant = VariantDef {
        name: VARIANT.to_string(),
        tag: 0,
        field_tys: Vec::new(),
        fields: decl.fields.iter().map(|f| f.ty.clone()).collect(),
        offsets: decl.fields.iter().map(|f| f.offset).collect(),
    };
    Some(EnumDef {
        name: decl.name.clone(),
        base: None,
        span: Span::none(),
        variants: vec![variant],
        struct_idx,
        size: decl.size,
        align: decl.align,
    })
}

/// `(p, q, ..)`, the parser standing on `(`.
pub(crate) fn parse(p: &mut Parser, depth: u32) -> Option<Pattern> {
    let start = p.span();
    p.bump();
    let mut subs = Vec::new();
    while !p.at(&TokKind::RParen) && !p.at_eof() {
        subs.push(p.types_pattern(depth + 1)?);
        if !p.eat(&TokKind::Comma) {
            break;
        }
    }
    let span = Parser::join(start, p.span());
    p.close(TokKind::RParen, "at the end of the tuple pattern");
    if subs.len() < 2 {
        p.dg.error(span, "a tuple pattern needs at least two elements");
        return None;
    }
    Some(Pattern::Tuple(subs, span))
}

pub(crate) fn check(ck: &mut Checker, subs: &[Pattern], span: Span, ty: &Type, subject: &Subject) {
    let Some(mut tuple) = shape(&ck.tcx, ty) else {
        if !ty.is_error() {
            let found = ck.tcx.name_of(ty);
            ck.dg.error(span, format!("tuple pattern does not fit the type {}", found));
        }
        // still declare the names, or every use of them is a second error
        for sub in subs {
            crate::sema_match::check_pattern(ck, sub, &Type::Error, subject, false);
        }
        return;
    };
    let fields = tuple.variants.remove(0).fields;
    if subs.len() != fields.len() {
        let message = format!("the tuple has {} elements, the pattern has {}", fields.len(), subs.len());
        ck.dg.error(span, message);
    }
    for (sub, field) in subs.iter().zip(&fields) {
        crate::sema_match::check_pattern(ck, sub, field, subject, false);
    }
}

/// Address, type and sub-pattern of every element of the tuple at `addr`.
fn elements<'a>(lo: &mut Lower, addr: Val, subs: &'a [Pattern], ty: &Type) -> Vec<(Val, Type, &'a Pattern)> {
    let Some(mut tuple) = shape(&lo.info.tcx, ty) else { return Vec::new() };
    let variant = tuple.variants.remove(0);
    let fields = variant.fields.into_iter().zip(variant.offsets);
    subs.iter().zip(fields).map(|(sub, (field, offset))| (lo.field_addr_at(addr, offset), field, sub)).collect()
}

pub(crate) fn tests(lo: &mut Lower, addr: Val, subs: &[Pattern], ty: &Type, fail: BlockId) -> Option<()> {
    for (element, field, sub) in elements(lo, addr, subs, ty) {
        if !sub.is_irrefutable() {
            crate::lower_match::emit_sub_test(lo, element, sub, &field, fail)?;
        }
    }
    Some(())
}

pub(crate) fn bind(lo: &mut Lower, addr: Val, subs: &[Pattern], ty: &Type) {
    for (element, field, sub) in elements(lo, addr, subs, ty) {
        crate::lower_match::bind_pattern(lo, element, sub, &field, None);
    }
}
