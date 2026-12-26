// SPDX-License-Identifier: MPL-2.0
//! Lowering of the error unions `E!T` to FIR (module `fehlerunionen`, SPEC §5.1).
//!
//! A union is a plain struct whose first `u32` is the code (`errors/mod.rs`),
//! `0` means success. So no new FIR instruction is needed here — just
//! `load`/`store`, one comparison and one branch.
//!
//!  * `mod.rs`  — constructors, implicit conversion at `return`/`let`, `==`
//!  * `flow.rs` — `try` and `catch`
//!  * `show.rs` — arguments of the step behind `f"{e}"`
//!
//! Constructors of a set WITH data are enum constructors (`lower_match.rs`).

mod flow;
mod show;

use std::cell::RefCell;

use crate::ast::{Expr, ExprId, ExprKind};
use crate::errors::{
    coerce_of, error_set_of, has_data, is_error_set_name, is_unit_union, variant_code, CoerceInfo,
    CoerceKind, CATCH_NAME, TRY_NAME,
};
use crate::fir::{CmpOp, FTy, Op, Val};
use crate::fx::HashSet;
use crate::lower::Lower;
use crate::types::Type;

/// Which sort of error union expression is this?
enum Kind {
    Try,
    Catch,
    /// `ErrorSet::Variant` of a set without data
    Ctor(i128),
}

thread_local! {
    /// Expressions whose implicit conversion is being produced right now. Keeps
    /// the access to the raw value from running into the conversion again.
    static BUSY: RefCell<HashSet<ExprId>> = RefCell::new(HashSet::default());
}

fn busy(id: ExprId) -> bool {
    BUSY.with(|b| b.borrow().contains(&id))
}

fn pending_coerce(e: &Expr) -> Option<CoerceInfo> {
    if busy(e.id) {
        return None;
    }
    coerce_of(e.id)
}

fn kind_of(e: &Expr) -> Option<Kind> {
    let name = match &e.kind {
        ExprKind::Call(n, _, _) => n.as_str(),
        _ => return None,
    };
    if name == TRY_NAME {
        return Some(Kind::Try);
    }
    if name == CATCH_NAME {
        return Some(Kind::Catch);
    }
    let (set, variant) = name.split_once("::")?;
    if !is_error_set_name(set) || has_data(set) {
        return None;
    }
    Some(Kind::Ctor(variant_code(set, variant)?))
}

fn args_of(e: &Expr) -> &[Expr] {
    match &e.kind {
        ExprKind::Call(_, a, _) => a,
        _ => &[],
    }
}

fn is_agg(t: &Type) -> bool {
    matches!(t, Type::Array(..) | Type::Struct(_))
}

// -------------------------------------------------------------------- Hooks

/// `// HOOK fehlerunionen` in `lower::lower_addr_inner`.
pub(crate) fn hook_addr(lo: &mut Lower, e: &Expr) -> Option<Option<Val>> {
    if let Some(c) = pending_coerce(e) {
        let (size, align) = (c.union.size.max(1), c.union.align.max(1));
        let slot = lo.alloca(size, align);
        return Some(write_union(lo, slot, e, &c).map(|()| slot));
    }
    let k = kind_of(e)?;
    Some(match k {
        Kind::Try => flow::try_value_addr(lo, e),
        Kind::Catch => flow::catch_slot(lo, e),
        Kind::Ctor(code) => ctor_addr(lo, e, code),
    })
}

/// `// HOOK fehlerunionen` in `lower::write_into_inner`.
pub(crate) fn hook_write_into(lo: &mut Lower, addr: Val, e: &Expr) -> Option<Option<()>> {
    if let Some(c) = pending_coerce(e) {
        return Some(write_union(lo, addr, e, &c));
    }
    let k = kind_of(e)?;
    Some(match k {
        Kind::Ctor(code) => {
            let c = lo.constant(FTy::U32, code);
            lo.store(FTy::U32, addr, c);
            Some(())
        }
        Kind::Try | Kind::Catch => {
            let src = match k {
                Kind::Try => flow::try_value_addr(lo, e),
                _ => flow::catch_slot(lo, e),
            }?;
            let t = lo.ty_of(e);
            copy_value(lo, addr, src, &t)
        }
    })
}

/// `// HOOK fehlerunionen` in `lower::lower_expr_inner` (scalar result).
pub(crate) fn hook_value(lo: &mut Lower, e: &Expr) -> Option<Option<Val>> {
    let k = kind_of(e)?;
    let t = lo.ty_of(e);
    if is_agg(&t) {
        return None; // aggregates run through `hook_addr`
    }
    let addr = match k {
        Kind::Try => flow::try_value_addr(lo, e),
        Kind::Catch => flow::catch_slot(lo, e),
        Kind::Ctor(_) => return None,
    };
    Some(match addr {
        Some(a) => {
            let ft = lo.fty_of(e)?;
            Some(lo.load(ft, a))
        }
        None => None,
    })
}

/// `// HOOK fehlerunionen` in `lower::lower_expr_stmt`.
pub(crate) fn hook_stmt(lo: &mut Lower, e: &Expr) -> Option<Option<()>> {
    let k = kind_of(e)?;
    Some(match k {
        Kind::Try => flow::try_value_addr(lo, e).map(|_| ()),
        Kind::Catch => flow::catch_slot(lo, e).map(|_| ()),
        Kind::Ctor(code) => ctor_addr(lo, e, code).map(|_| ()),
    })
}

/// `// HOOK fehlerunionen` in `lower::lower_stmt` (`return value`).
/// Yields `None` when no implicit conversion is needed.
pub(crate) fn hook_return(lo: &mut Lower, v: &Expr) -> Option<Option<()>> {
    let c = pending_coerce(v)?;
    Some(do_return(lo, v, &c))
}

/// `// HOOK fehlerunionen`: `return` without a value and the end of the body
/// of an `E!()` function. A union that fits a register is returned as the
/// constant 0 by the caller of this hook; the one behind `sret` is written
/// here.
pub(crate) fn hook_success_without_value(lo: &mut Lower, ret: &Type) -> Option<()> {
    if let Some(dst) = lo.sret {
        if is_unit_union(ret) {
            let zero = lo.constant(FTy::U32, 0);
            lo.store(FTy::U32, dst, zero);
            lo.ret_term(Some(dst));
        }
    }
    Some(())
}

/// `// HOOK fehlerunionen` in `lower::lower_stmt` (`let x: E!T = value`).
pub(crate) fn hook_let(lo: &mut Lower, name: &str, init: &Expr) -> Option<Option<()>> {
    let c = pending_coerce(init)?;
    let (size, align) = (c.union.size.max(1), c.union.align.max(1));
    let slot = lo.alloca(size, align);
    Some(write_union(lo, slot, init, &c).map(|()| lo.declare(name, slot)))
}

/// `// HOOK fehlerunionen` in `lower::lower_call`: the type of an argument
/// converted implicitly into an error union — that argument crosses the
/// call boundary as an aggregate (abi.rs), not as a success value.
pub(crate) fn hook_arg_type(e: &Expr) -> Option<Type> {
    let c = pending_coerce(e)?;
    Some(Type::Struct(c.union.struct_idx))
}

/// `// HOOK fehlerunionen` in `lower::lower_binary`: `e == E::NotFound`.
pub(crate) fn hook_binary(
    lo: &mut Lower,
    op: crate::ast::BinOp,
    a: &Expr,
    b: &Expr,
) -> Option<Option<Val>> {
    use crate::ast::BinOp;
    let cmp = match op {
        BinOp::Eq => CmpOp::Eq,
        BinOp::Ne => CmpOp::Ne,
        _ => return None,
    };
    error_set_of(&lo.ty_of(a))?;
    error_set_of(&lo.ty_of(b))?;
    Some(cmp_codes(lo, cmp, a, b))
}

fn cmp_codes(lo: &mut Lower, cmp: CmpOp, a: &Expr, b: &Expr) -> Option<Val> {
    let aa = lo.lower_addr(a)?;
    let av = lo.load(FTy::U32, aa);
    let ba = lo.lower_addr(b)?;
    let bv = lo.load(FTy::U32, ba);
    Some(lo.push(
        FTy::Bool,
        Op::Cmp { op: cmp, ty: FTy::U32, a: av, b: bv },
    ))
}

// ---------------------------------------------------------- Building blocks

/// Writes the union to `addr` — success value or error.
fn write_union(lo: &mut Lower, addr: Val, e: &Expr, c: &CoerceInfo) -> Option<()> {
    BUSY.with(|b| b.borrow_mut().insert(e.id));
    let r = write_union_inner(lo, addr, e, c);
    BUSY.with(|b| {
        b.borrow_mut().remove(&e.id);
    });
    r
}

fn write_union_inner(lo: &mut Lower, addr: Val, e: &Expr, c: &CoerceInfo) -> Option<()> {
    match c.kind {
        CoerceKind::FromValue => {
            let zero = lo.constant(FTy::U32, 0);
            lo.store(FTy::U32, addr, zero);
            if c.union.val_ty == Type::Void {
                return lo.lower_expr_stmt(e);
            }
            // Layer field access <-> storage location (layout.rs, DESIGN_GOALS 8)
            let va = lo.field_addr_at(addr, c.union.val_off);
            lo.write_into(va, e)
        }
        // An error value with data stands at the start of the union.
        CoerceKind::FromError if c.union.err_size > crate::errors::CODE_SIZE => {
            lo.write_into(addr, e)
        }
        CoerceKind::FromError => {
            let code = error_code(lo, e)?;
            lo.store(FTy::U32, addr, code);
            Some(())
        }
    }
}

/// Error code of an expression with the type of a set without data.
fn error_code(lo: &mut Lower, e: &Expr) -> Option<Val> {
    if let Some(Kind::Ctor(code)) = kind_of(e) {
        return Some(lo.constant(FTy::U32, code));
    }
    let a = lo.lower_addr(e)?;
    Some(lo.load(FTy::U32, a))
}

fn ctor_addr(lo: &mut Lower, e: &Expr, code: i128) -> Option<Val> {
    let (size, align) = lo.size_align(&lo.ty_of(e));
    let slot = lo.alloca(size, align);
    let c = lo.constant(FTy::U32, code);
    lo.store(FTy::U32, slot, c);
    Some(slot)
}

/// Copies a value of type `t` from `src` to `dst`.
fn copy_value(lo: &mut Lower, dst: Val, src: Val, t: &Type) -> Option<()> {
    if is_agg(t) {
        let size = lo.size_align(t).0;
        lo.push_void(FTy::Void, Op::CopyMem { dst, src, size });
        return Some(());
    }
    let ft = match scalar_fty(t) {
        Some(f) => f,
        None => return Some(()),
    };
    let v = lo.load(ft, src);
    lo.store(ft, dst, v);
    Some(())
}

/// **ROUND 68** — this used to be a COPY of `lower::scalar_fty`, and the copy
/// had lost `Type::F64`. `copy_value` therefore silently copied NOTHING for
/// an `E!f64`: the success value never reached its slot, and what came out
/// the other side was whatever happened to lie there
/// (docs/ROUND63.md, gap 2 — "this bug is dangerous because it is SILENT").
/// There is only ONE table now; a type added to the language cannot be
/// forgotten here a second time.
fn scalar_fty(t: &Type) -> Option<FTy> {
    match crate::lower::scalar_fty_pub(t) {
        // `void` carries no value that could be copied. The `None` says
        // "nothing to do", not "unknown type" — that difference is why this
        // wrapper exists at all.
        None | Some(FTy::Void) => None,
        Some(f) => Some(f),
    }
}

/// `return` with implicit conversion into the union of the function.
fn do_return(lo: &mut Lower, v: &Expr, c: &CoerceInfo) -> Option<()> {
    // `return E::Variant` is the error path, `return value` the success path —
    // the type checker has decided that already (`CoerceKind`).
    let error_path = matches!(c.kind, CoerceKind::FromError);
    match lo.sret {
        Some(dst) => {
            write_union(lo, dst, v, c)?;
            if error_path {
                lo.ret_term_error(Some(dst));
            } else {
                lo.ret_term(Some(dst));
            }
        }
        None => {
            // Up to 8 bytes the union sits as one word in `rax`
            // (abi.rs). The scratch slot is zeroed, so that the
            // padding bytes hold the same value at every build stage.
            let slot = lo.alloca(8, 8);
            let zero = lo.constant(FTy::I64, 0);
            lo.store(FTy::I64, slot, zero);
            write_union(lo, slot, v, c)?;
            let w = lo.load(FTy::I64, slot);
            if error_path {
                lo.ret_term_error(Some(w));
            } else {
                lo.ret_term(Some(w));
            }
        }
    }
    Some(())
}
