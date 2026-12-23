// SPDX-License-Identifier: MPL-2.0
//! Shifts and rotates, computed in the register of the result.

use super::*;

/// The distance is an immediate or `cl`. rcx is nobody's home, so it is filled first; after that
/// the result may overwrite whatever register the distance lived in.
pub(super) fn emit_shift(e: &mut Emitter, ra: &Ra, op: BinOp, ty: FTy, a: Val, distance: Val, d: Val) {
    let bits = if ty.bits() > 32 { 64 } else { 32 };
    let mnemonic = match op {
        BinOp::Rotl => "rol",
        BinOp::Shl => "shl",
        _ if ty.signed() => "sar",
        _ => "shr",
    };
    // An immediate is masked like the CPU masks `cl`, which keeps it within imm8.
    let amount = match ra.a.imm(distance) {
        Some(k) => (k & (bits as i64 - 1)).to_string(),
        None => {
            ra.load_full(e, "rcx", distance);
            "cl".to_string()
        }
    };
    let target = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => "rax",
    };
    ra.load_ext(e, target, a, ty, bits);
    e.line(&format!("{} {}, {}", mnemonic, rn(target, bits), amount));
    ra.store_dst(e, d, target);
}
