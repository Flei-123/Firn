// SPDX-License-Identifier: MPL-2.0
//! Checked arithmetic and checked indexing (SPEC section 13).

use super::*;

// ROUND 72 -- checked "+ - *" (SPEC section 13, item L9). Loaded
// fresh into rax/rcx here (unlike the preloader path above, which
// this instruction never takes -- the caller's overflow test needs
// BOTH operands sitting in known registers, so nothing about this
// one may be folded into an address computation).
pub(super) fn emit_checked_binary(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    op: &BinOp,
    a: &Val,
    b: &Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: checked binary operation without target")?;
    // ROUND 90, stage 2d -- the DIRECT form. See `checked_direct`.
    if checked_direct(e, ra, *op, ty, *a, *b, d, msg, site) {
        return Ok(());
    }
    if *op == BinOp::Mul && checked_mul::checked_mul(e, ra, i, *a, *b, d, msg, site)? {
        return Ok(());
    }
    ra.load_ext(e, "rax", *a, ty, 64);
    ra.load_ext(e, "rcx", *b, ty, 64);
    crate::panic_rt::emit_checked_bin(e, *op, ty, msg, site, &|e: &mut Emitter| {
        // ROUND 90: the failure arm reloads instead of finding the
        // values on the stack. `rcx` before `rdx`: if `b` lives in
        // rdx the first load rescues it, and `a` can never live in
        // rdx at a checked operation (`op_pins`).
        ra.load_ext(e, "rcx", *b, ty, 64);
        ra.load_ext(e, "rdx", *a, ty, 64);
    });
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_checked_division(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    op: &BinOp,
    a: &Val,
    b: &Val,
    msg_zero: &str,
    msg_range: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: checked division without target")?;
    // ROUND SPEED -- a CONSTANT divisor makes both checks dead.
    // `b == 0` is decided at compile time, and the signed special
    // case `MIN / -1` needs `b == -1`; `emit_div_const` refuses both
    // constants, so reaching it means neither check can ever fire.
    // What is left is the division, and it does not need `div`.
    if let Some(k) = ra.a.imm(*b) {
        if emit_div_const(e, ra, *op, ty, *a, k, d) {
            return Ok(());
        }
    }
    ra.load_ext(e, "rax", *a, ty, 64);
    ra.load_ext(e, "rcx", *b, ty, 64);
    crate::panic_rt::emit_checked_div(e, *op, ty, msg_zero, msg_range, site, &|e: &mut Emitter| {
        ra.load_ext(e, "rcx", *b, ty, 64);
        ra.load_ext(e, "rdx", *a, ty, 64);
    });
    let res = if *op == BinOp::Div { "rax" } else { "rdx" };
    ra.store_dst(e, d, res);
    Ok(())
}

pub(super) fn emit_checked_conversion(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    src: &Val,
    from: &FTy,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: checked cast without target")?;
    ra.load_ext(e, "rax", *src, *from, 64);
    crate::panic_rt::emit_checked_cast(e, *from, ty, msg, site, &|e: &mut Emitter| {
        ra.load_ext(e, "rdx", *src, *from, 64);
    });
    ra.store_dst(e, d, "rax");
    Ok(())
}

// ROUND 89 -- the checked ARRAY INDEX (SPEC section 13, item L9).
// The index is a `usize`, so ONE unsigned comparison against the
// length decides both ends at once.
pub(super) fn emit_checked_index(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    idx: &Val,
    len: &u64,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: checked index without target")?;
    if checked_idx_direct(e, ra, *idx, IdxLen::Const(*len), d, msg, site) {
        return Ok(());
    }
    ra.load_ext(e, "rax", *idx, ty, 64);
    crate::panic_rt::emit_checked_idx(e, *len, msg, site);
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_checked_index_dynamic(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    idx: &Val,
    len: &Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: checked index without target")?;
    if checked_idx_direct(e, ra, *idx, IdxLen::Val(*len), d, msg, site) {
        return Ok(());
    }
    ra.load_ext(e, "rax", *idx, ty, 64);
    ra.load_ext(e, "rcx", *len, FTy::U64, 64);
    crate::panic_rt::emit_checked_idx_v(e, msg, site);
    ra.store_dst(e, d, "rax");
    Ok(())
}
