// SPDX-License-Identifier: MPL-2.0
//! Checked `*` for 32 and 64 bit operands, computed where the operands are.
//!
//! An unsigned product with a constant `k` overflows exactly when the other factor is above
//! `MAX / k`. That comparison needs neither `mul` nor `rdx`, and the product itself is then the
//! unchecked one (`lea`, `shl` or `imul` with an immediate). Every other form keeps both operands
//! in place until the branch, because the failure arm prints them.
//! `FIRN_NO_CHECKED_MUL=1` switches it off.

use super::*;
use crate::panic_rt::{emit_checked_tail, overflow_condition, SiteCounter};

struct CheckedMul<'a> {
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    msg: &'a str,
}

/// Yields false when the shape does not fit; nothing is emitted then.
pub(super) fn checked_mul(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    a: Val,
    b: Val,
    d: Val,
    msg: &str,
    site: &mut SiteCounter,
) -> Result<bool, String> {
    let bits = i.ty.bits();
    if !matches!(bits, 32 | 64) || ra.a.imm(a).is_some() || std::env::var_os("FIRN_NO_CHECKED_MUL").is_some() {
        return Ok(false);
    }
    let m = CheckedMul { ty: i.ty, a, b, d, msg };
    if i.ty.signed() {
        return Ok(m.signed(e, ra, site));
    }
    match ra.a.imm(b) {
        Some(k) => m.unsigned_constant(e, ra, k, site),
        None => Ok(m.unsigned(e, ra, site)),
    }
}

impl CheckedMul<'_> {
    fn branch(&self, e: &mut Emitter, ra: &Ra, condition: &str, site: &mut SiteCounter) {
        emit_checked_tail(e, BinOp::Mul, self.ty, condition, self.msg, site, &|e: &mut Emitter| {
            ra.load_ext(e, "rcx", self.b, self.ty, 64);
            ra.load_ext(e, "rdx", self.a, self.ty, 64);
        });
    }

    fn unsigned_constant(&self, e: &mut Emitter, ra: &Ra, k: i64, site: &mut SiteCounter) -> Result<bool, String> {
        let bits = self.ty.bits();
        let max = u64::MAX >> (64 - bits);
        let factor = k as u64 & max;
        if factor < 2 || i32::try_from(factor).is_err() {
            return Ok(false);
        }
        let limit = max / factor;
        let operand = ra.opnd_w(self.a, bits);
        if limit < IMM32_LIMIT as u64 {
            e.line(&format!("cmp {}, {}", operand, limit));
            self.branch(e, ra, "a", site);
        } else if factor.is_power_of_two() {
            e.line(&format!("mov rax, {}", operand));
            e.line(&format!("shr rax, {}", bits - factor.trailing_zeros()));
            self.branch(e, ra, "ne", site);
        } else {
            e.line(&format!("mov rax, {}", limit));
            e.line(&format!("cmp rax, {}", operand));
            self.branch(e, ra, "b", site);
        }
        emit_bin(e, ra, BinOp::Mul, self.ty, self.a, self.b, self.d)?;
        Ok(true)
    }

    /// `mul` writes rdx before the failure arm reads the operands.
    fn unsigned(&self, e: &mut Emitter, ra: &Ra, site: &mut SiteCounter) -> bool {
        if [self.a, self.b].iter().any(|v| ra.a.place(*v) == Loc::Reg("rdx")) {
            return false;
        }
        ra.load_ext(e, "rax", self.a, self.ty, self.ty.bits());
        e.line(&format!("mul {}", self.memory_or_register(ra, self.b)));
        self.branch(e, ra, overflow_condition(self.ty), site);
        ra.store_dst(e, self.d, "rax");
        true
    }

    fn signed(&self, e: &mut Emitter, ra: &Ra, site: &mut SiteCounter) -> bool {
        let bits = self.ty.bits();
        let factor = ra.a.imm(self.b);
        if factor.map_or(false, |k| i32::try_from(k).is_err()) {
            return false;
        }
        let target = match ra.a.loc(self.d) {
            Loc::Reg(r) if ![self.a, self.b].iter().any(|v| ra.a.place(*v) == Loc::Reg(r)) => r,
            _ => "rax",
        };
        if let Some(k) = factor {
            let operand = self.memory_or_register(ra, self.a);
            e.line(&format!("imul {}, {}, {}", rn(target, bits), operand, k));
        } else {
            ra.load_ext(e, target, self.a, self.ty, bits);
            e.line(&format!("imul {}, {}", rn(target, bits), self.memory_or_register(ra, self.b)));
        }
        self.branch(e, ra, overflow_condition(self.ty), site);
        ra.store_dst(e, self.d, target);
        true
    }

    fn memory_or_register(&self, ra: &Ra, v: Val) -> String {
        ra.opnd_w(v, self.ty.bits())
    }
}
