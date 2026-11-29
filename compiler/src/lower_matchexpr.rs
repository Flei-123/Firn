// SPDX-License-Identifier: MPL-2.0
use crate::ast::Expr;
use crate::fir::Val;
use crate::lower::{scalar_fty_pub, Lower};
use crate::sema_match::{match_index_of, match_info, MatchKind};

pub(crate) fn is_value_match(name: &str) -> bool {
    match_index_of(name)
        .and_then(match_info)
        .is_some_and(|info| info.kind != MatchKind::Stmt)
}

pub(crate) fn write_into(lo: &mut Lower, e: &Expr, name: &str, addr: Val) -> Option<()> {
    match match_index_of(name) {
        Some(idx) => crate::lower_match::lower_match_into(lo, idx, e.span, Some(addr)),
        None => lo.ice(e.span, "unknown pattern match"),
    }
}

pub(crate) fn lower_addr(lo: &mut Lower, e: &Expr, name: &str) -> Option<Val> {
    let t = lo.ty_of(e);
    let (size, align) = lo.size_align(&t);
    let slot = lo.alloca(size, align);
    write_into(lo, e, name, slot)?;
    Some(slot)
}

pub(crate) fn lower_value(lo: &mut Lower, e: &Expr, name: &str) -> Option<Val> {
    let t = lo.ty_of(e);
    let slot = lower_addr(lo, e, name)?;
    match scalar_fty_pub(&t) {
        Some(ft) => Some(lo.load(ft, slot)),
        None => Some(slot),
    }
}
