// SPDX-License-Identifier: MPL-2.0
//! `try` and `catch`:
//!  * `try a` — on an error leave the function with it, else `a.__val`
//!  * `a catch b` — `a.__val` on success, else the handler `b`

use super::{args_of, copy_value};
use crate::ast::Expr;
use crate::errors::{catch_bind, catch_of, try_of, TryInfo, UnionInfo, Wrap, CODE_SIZE};
use crate::fir::{CmpOp, FTy, Op, Term, Val};
use crate::lower::Lower;
use crate::types::Type;

/// `try a` — yields the address of the success value; on the error case the
/// function is left carrying the error of `a`.
pub(super) fn try_value_addr(lo: &mut Lower, e: &Expr) -> Option<Val> {
    let Some(ti) = try_of(e.id) else {
        return lo.ice(e.span, "'try' without error union");
    };
    let Some(arg) = args_of(e).first().cloned() else {
        return lo.ice(e.span, "'try' without operand");
    };
    let src = lo.lower_addr(&arg)?;
    let (code, bad) = test_code(lo, src, CmpOp::Ne);
    let fail = lo.new_block();
    let cont = lo.new_block();
    lo.set_term(Term::BrCond { cond: bad, then_bb: fail, else_bb: cont });
    lo.cur = fail;
    leave_with_error(lo, &ti, src, code)?;
    lo.cur = cont;
    // Layer field access <-> storage location (layout.rs, DESIGN_GOALS 8)
    Some(lo.field_addr_at(src, ti.inner.val_off))
}

/// Loads the code of the union at `src` and compares it with 0.
fn test_code(lo: &mut Lower, src: Val, op: CmpOp) -> (Val, Val) {
    let code = lo.load(FTy::U32, src);
    let zero = lo.constant(FTy::U32, 0);
    let test = lo.push(FTy::Bool, Op::Cmp { op, ty: FTy::U32, a: code, b: zero });
    (code, test)
}

/// Leaves the function with the error of the union at `src` (`try`).
fn leave_with_error(lo: &mut Lower, ti: &TryInfo, src: Val, code: Val) -> Option<()> {
    // ERROR PATH: the `errdefer` statements run here as well.
    match lo.sret {
        Some(dst) => {
            write_error(lo, dst, ti, src, code);
            lo.ret_term_error(Some(dst));
        }
        None => {
            let slot = lo.alloca(8, 8);
            let zero = lo.constant(FTy::I64, 0);
            lo.store(FTy::I64, slot, zero);
            write_error(lo, slot, ti, src, code);
            let w = lo.load(FTy::I64, slot);
            lo.ret_term_error(Some(w));
        }
    }
    Some(())
}

/// Writes the error at `src` into the union at `dst`, wrapped when the sets
/// differ.
fn write_error(lo: &mut Lower, dst: Val, ti: &TryInfo, src: Val, code: Val) {
    let at = match ti.wrap {
        Some(Wrap { tag, offset }) => {
            let t = lo.constant(FTy::U32, tag);
            lo.store(FTy::U32, dst, t);
            lo.field_addr_at(dst, offset)
        }
        None => dst,
    };
    copy_error(lo, at, src, &ti.inner, code);
}

/// Copies an error value: the code alone, or the whole enum of a set with data.
fn copy_error(lo: &mut Lower, dst: Val, src: Val, from: &UnionInfo, code: Val) {
    if from.err_size > CODE_SIZE {
        let size = from.err_size;
        lo.push_void(FTy::Void, Op::CopyMem { dst, src, size });
    } else {
        lo.store(FTy::U32, dst, code);
    }
}

/// `a catch b` — yields the address of the result (success value or fallback).
pub(super) fn catch_slot(lo: &mut Lower, e: &Expr) -> Option<Val> {
    let Some(ci) = catch_of(e.id) else {
        return lo.ice(e.span, "'catch' without error union");
    };
    let args = args_of(e).to_vec();
    let (Some(lhs), Some(rhs)) = (args.first(), args.get(1)) else {
        return lo.ice(e.span, "'catch' without two operands");
    };
    let (size, align) = lo.size_align(&ci.inner.val_ty);
    let slot = lo.alloca(size.max(1), align.max(1));
    let src = lo.lower_addr(lhs)?;
    let (code, good) = test_code(lo, src, CmpOp::Eq);
    let ok_bb = lo.new_block();
    let old_bb = lo.new_block();
    let join = lo.new_block();
    lo.set_term(Term::BrCond { cond: good, then_bb: ok_bb, else_bb: old_bb });

    lo.cur = ok_bb;
    // Layer field access <-> storage location (layout.rs, DESIGN_GOALS 8)
    let va = lo.field_addr_at(src, ci.inner.val_off);
    copy_value(lo, slot, va, &ci.inner.val_ty)?;
    if !lo.terminated() {
        lo.set_term(Term::Br(join));
    }

    lo.cur = old_bb;
    handle(lo, e, rhs, &ci.inner, src, code, slot)?;
    if !lo.terminated() {
        lo.set_term(Term::Br(join));
    }

    lo.cur = join;
    Some(slot)
}

/// The handler branch: binds the error to `e` and produces the fallback.
fn handle(
    lo: &mut Lower,
    e: &Expr,
    rhs: &Expr,
    from: &UnionInfo,
    src: Val,
    code: Val,
    slot: Val,
) -> Option<()> {
    let bind = catch_bind(e.id);
    if let Some(name) = &bind {
        lo.enter();
        // A slot of its own: the handler may outlive the temporary the union
        // stands in.
        let align = if from.err_size > CODE_SIZE { from.align } else { CODE_SIZE };
        let eslot = lo.alloca(from.err_size, align);
        copy_error(lo, eslot, src, from, code);
        lo.declare(name, eslot);
    }
    if from.val_ty == Type::Void {
        lo.lower_expr_stmt(rhs)?;
    } else {
        lo.write_into(slot, rhs)?;
    }
    if bind.is_some() {
        lo.leave();
    }
    Some(())
}
