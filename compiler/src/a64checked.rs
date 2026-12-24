// SPDX-License-Identifier: MPL-2.0
//! Checked `+ - *` for AArch64 computed where the operands are (`panic_rt_a64::emit_checked_direct`).

use crate::codegen_a64::{load_ext, store_dst, widen_const, Frame, A, B};
use crate::codegen_x86::Emitter;
use crate::fir::{BinOp, FTy, Val};
use crate::panic_rt::SiteCounter;
use crate::panic_rt_a64::{emit_checked_direct, Rhs};

/// Takes a result that may not be written over its operands.
const SPARE: &str = "x11";
const IMM12_MAX: i64 = 4095;

/// Emits `d = a op b` with its check. `op` and `ty` satisfy `panic_rt_a64::has_direct_form`.
pub(crate) fn emit(
    e: &mut Emitter,
    fr: &Frame,
    op: BinOp,
    ty: FTy,
    (d, a, b): (Val, Val, Val),
    msg: &str,
    site: &mut SiteCounter,
) {
    let ra = operand(e, fr, a, ty, A);
    let small = fr.ra.imm(b).map(|c| widen_const(c, ty, 64)).filter(|c| (0..=IMM12_MAX).contains(c));
    let rhs = match small {
        Some(c) if op != BinOp::Mul => Rhs::Imm(c as u64),
        _ => Rhs::Reg(operand(e, fr, b, ty, B)),
    };
    let own = fr.ra.reg(d);
    let wanted = own.unwrap_or(A);
    let rb = match rhs {
        Rhs::Reg(r) => Some(r),
        Rhs::Imm(_) => None,
    };
    let lost = match op {
        BinOp::Mul => wanted == ra || rb == Some(wanted),
        _ => wanted == ra && rb == Some(wanted),
    };
    let rd = if lost { SPARE } else { wanted };
    let emitted = emit_checked_direct(e, op, ty, msg, site, rd, ra, rhs);
    debug_assert!(emitted, "the registers were chosen to fit the direct form");
    if own != Some(rd) {
        store_dst(e, fr, d, rd);
    }
}

/// The register that already holds `v`, or `scratch` after loading it there.
fn operand(e: &mut Emitter, fr: &Frame, v: Val, ty: FTy, scratch: &'static str) -> &'static str {
    if let Some(r) = fr.ra.reg(v) {
        return r;
    }
    load_ext(e, fr, scratch, v, ty, 64);
    scratch
}
