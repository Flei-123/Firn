// SPDX-License-Identifier: MPL-2.0
//! Lock guards of `std.sync` (docs/THREADS.md).
//!
//! * The field `value` of a guard is a pointer in memory and the protected place in the
//!   source: `g.value += 1` and `g.value.push(x)` change what the lock protects. A guard
//!   whose pointer is `*T` (a read lock) gives read access only.
//! * A guard that is only looked into (`m.lock().value`) is a temporary: it is dropped,
//!   and the lock released, when the statement or the condition around it is done.
//!
//! Twin: `lib/firnc1/lockguard.fi`.

use std::cell::RefCell;

use crate::ast::{Expr, ExprKind, UnOp};
use crate::fir::{FTy, Val};
use crate::lower::Lower;
use crate::types::{StructDef, Type, TypeCtx};

pub(crate) const PLACE: &str = "value";

/// A struct with this field and a pointer field `value` is a guard.
pub(crate) const MARKER: &str = "guard_word";

thread_local! {
    /// Temporaries of the statement being lowered that still have to be dropped.
    static TEMPS: RefCell<Vec<(Val, Type)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn is_guard(s: &StructDef) -> bool {
    s.field(MARKER).is_some() && s.field(PLACE).is_some_and(|f| matches!(f.ty, Type::Ptr { .. }))
}

pub(crate) fn is_guard_type(tcx: &TypeCtx, t: &Type) -> bool {
    matches!(t, Type::Struct(i) if tcx.structs.get(*i).is_some_and(is_guard))
}

/// The type of `struct.field` in the source, when it names the place behind a guard,
/// and whether that place may be written.
pub(crate) fn place_type(s: &StructDef, field: &str) -> Option<(Type, bool)> {
    if field != PLACE || !is_guard(s) {
        return None;
    }
    match &s.field(field)?.ty {
        Type::Ptr { inner, mutable, .. } => Some(((**inner).clone(), *mutable)),
        _ => None,
    }
}

/// The source type of a field: the stored one, or the protected place.
pub(crate) fn field_source_type(s: &StructDef, field: &str, stored: &Type) -> Type {
    place_type(s, field).map_or_else(|| stored.clone(), |(t, _)| t)
}

/// `// HOOK guard` behind `field_addr`: from the address of the field to the place.
pub(crate) fn lower_place(lo: &mut Lower, addr: Val, sidx: usize, field: &str) -> Val {
    let behind = field == PLACE && lo.info.tcx.structs.get(sidx).is_some_and(is_guard);
    if behind {
        lo.load(FTy::Ptr, addr)
    } else {
        addr
    }
}

/// Does `base` of a field access create a guard that nobody else owns?
fn is_temporary(base: &Expr) -> bool {
    !matches!(
        base.kind,
        ExprKind::Ident(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::Unary(UnOp::Deref, _)
    )
}

/// `// HOOK guard` of a field access: the guard value at `addr` came out of `base`.
pub(crate) fn note_temporary(lo: &mut Lower, base: &Expr, addr: Val) {
    if !is_temporary(base) {
        return;
    }
    let ty = lo.ty_of(base);
    if is_guard_type(&lo.info.tcx, &ty) {
        TEMPS.with(|t| t.borrow_mut().push((addr, ty)));
    }
}

pub(crate) fn mark() -> usize {
    TEMPS.with(|t| t.borrow().len())
}

/// Drops the temporaries made since `mark`, the newest first.
pub(crate) fn release_since(lo: &mut Lower, mark: usize) {
    while TEMPS.with(|t| t.borrow().len()) > mark {
        if let Some((addr, ty)) = TEMPS.with(|t| t.borrow_mut().pop()) {
            lo.emit_drop(addr, &ty);
        }
    }
}

/// Leaving early (`return`, `try`): everything live is dropped, the list stays for the
/// code behind the jump.
pub(crate) fn release_on_exit(lo: &mut Lower) {
    let live = TEMPS.with(|t| t.borrow().clone());
    for (addr, ty) in live.iter().rev() {
        lo.emit_drop(*addr, ty);
    }
}
