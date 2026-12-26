// SPDX-License-Identifier: MPL-2.0
//! `for x in text`: what such a loop yields and how it reaches `lib/std/textiter.fi`.
//! The loop counter counts turns; where the next character starts is kept in a cursor of its own.

use crate::ast::Expr;
use crate::diag::Span;
use crate::fir::{FTy, Op, Val};
use crate::lower::Lower;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

/// The module the prelude loads for loops over text.
pub(crate) const MODULE: &str = "textiter";
const COUNT: &str = "textiter__count";
const NEXT: &str = "textiter__next";
const BYTE_VIEW: &str = "textiter__StrBytes";

fn pointee(t: &Type) -> &Type {
    match t {
        Type::Ptr { inner, .. } => inner,
        other => other,
    }
}

/// Is this the view `text.bytes()` hands out?
pub(crate) fn is_byte_view(tcx: &TypeCtx, sidx: usize) -> bool {
    tcx.structs.get(sidx).is_some_and(|s| s.name == BYTE_VIEW)
}

/// Does a loop over `t` yield characters?
pub(crate) fn walks_characters(t: &Type) -> bool {
    crate::strtype::is_str_like(pointee(t))
}

/// Reports a loop over text in a build that did not load the decoder.
pub(crate) fn require_runtime(ck: &mut Checker, span: Span) {
    if !ck.fns.contains_key(NEXT) {
        ck.dg.error(span, format!("'for ... in' over a text needs 'import std.{}'", MODULE));
    }
}

/// The number of turns of a loop over text: its characters, not its octets.
pub(crate) fn lower_count(lo: &mut Lower, data: Val, len: Val) -> Val {
    lo.push(FTy::U64, Op::Call { name: COUNT.to_string(), args: vec![data, len] })
}

/// The character of this turn; returns the address of a slot that holds it.
pub(crate) fn lower_element(lo: &mut Lower, base: &Expr, turn: &Expr) -> Option<Val> {
    let (data, len) = crate::foreach::seq_words(lo, base)?;
    let turn = lo.lower_expr(turn)?;
    let cursor = lo.alloca(8, 8);
    let ch = lo.push(FTy::U32, Op::Call { name: NEXT.to_string(), args: vec![data, len, turn, cursor] });
    let slot = lo.alloca(4, 4);
    lo.store(FTy::U32, slot, ch);
    Some(slot)
}
