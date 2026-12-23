// SPDX-License-Identifier: MPL-2.0
//! Bounds-checked indexing and wrapping/saturating arithmetic.

use super::*;

pub(super) const IMM32_LIMIT: i64 = 0x8000_0000;

pub(super) fn is_plain_word(t: FTy) -> bool {
    matches!(t, FTy::U64 | FTy::I64)
}

pub(super) enum IdxLen {
    Const(u64),
    Val(Val),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn checked_idx_direct(
    e: &mut Emitter,
    ra: &Ra,
    idx: Val,
    len: IdxLen,
    d: Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> bool {
    if std::env::var_os("FIRN_NO_CHECKED_IDX_DIRECT").is_some() {
        return false;
    }
    // `idxreuse.rs` leaves checks whose result nobody reads.
    let target = match ra.a.loc(d) {
        _ if ra.read.get(d as usize) == Some(&0) => None,
        Loc::Reg(r) => Some(rn(r, 64)),
        Loc::Slot(_) => return false,
    };
    if ra.a.imm(idx).is_some() || !is_plain_word(ra.f.val_ty(idx)) {
        return false;
    }
    let len_opnd = match &len {
        IdxLen::Const(n) if *n < IMM32_LIMIT as u64 => n.to_string(),
        IdxLen::Const(_) => return false,
        IdxLen::Val(v) => match ra.a.imm(*v) {
            Some(k) if !(0..IMM32_LIMIT).contains(&k) => return false,
            _ if !is_plain_word(ra.f.val_ty(*v)) => return false,
            _ => ra.opnd_w(*v, 64),
        },
    };
    let idx_opnd = ra.opnd_w(idx, 64);
    if idx_opnd.contains('[') && len_opnd.contains('[') {
        return false;
    }
    crate::panic_rt::emit_checked_idx_cold(e, &idx_opnd, &len_opnd, msg, site, &|e: &mut Emitter| {
        match &len {
            IdxLen::Const(n) => e.line(&format!("mov rcx, {}", n)),
            IdxLen::Val(v) => ra.load_ext(e, "rcx", *v, FTy::U64, 64),
        }
        ra.load_ext(e, "rdx", idx, FTy::U64, 64);
    });
    if let Some(dst_opnd) = target.filter(|t| *t != idx_opnd) {
        e.line(&format!("mov {}, {}", dst_opnd, idx_opnd));
    }
    true
}

/// **ROUND 90, STAGE 2d** — a checked `+` or `-` computed IN THE TARGET
/// REGISTER, with the second operand as an immediate or a memory operand.
///
/// The unchecked path has done this since round 51 (`emit_bin` below): if
/// the result has a register, `add r13, 1` is the whole instruction. The
/// checked path did not — it loaded BOTH operands into rax/rcx first,
/// because the failure arm has to print them and `panic_rt` was written
/// around that pair of registers. So `k = k + 1` inside a loop cost
///
///     mov rax, r12 / mov rcx, 1 / add rax, rcx / jc site / mov r12, rax
///
/// where `release-fast` needs `lea r12, [r12+1]`. Four instructions of
/// difference on the counter of every loop in the program, and nothing in
/// them was the check.
///
/// This is the same shape as the unchecked one plus the branch:
///
///     add r12, 1 / jc site
///
/// The failure arm cannot reload `a` any more when `a` lived in the target
/// register — it has just been overwritten. It does not have to: for `+`
/// the original is `d - b`, for `-` it is `d + b`, both exact in two's
/// complement at the width the operation was carried out in. The arm
/// recomputes it, out of line, on the path that never returns.
///
/// Returns `false` when the shape does not fit (no target register, the
/// second operand living in the target register, a multiplication); the
/// caller then emits the rax/rcx form exactly as before.
#[allow(clippy::too_many_arguments)]
pub(super) fn checked_direct(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> bool {
    if !matches!(op, BinOp::Add | BinOp::Sub) {
        return false;
    }
    if std::env::var_os("FIRN_NO_CHECKED_DIRECT").is_some() {
        return false;
    }
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => return false,
    };
    // The second operand may not live where the result is about to be
    // written: `add r12, r12` would read the half finished value, and the
    // failure arm could not reload it either.
    if matches!(ra.a.place(b), Loc::Reg(r) if r == dr) {
        return false;
    }
    let bits = ty.bits().max(8);
    let ob = ra.opnd_w(b, bits);
    if ob == rn(dr, bits) {
        return false;
    }
    // An immediate wider than 32 bits has no `add r64, imm` form.
    if let Some(k) = ra.a.imm(b) {
        if i32::try_from(k).is_err() {
            return false;
        }
    }
    ra.load_ext(e, dr, a, ty, bits);
    let m = if op == BinOp::Add { "add" } else { "sub" };
    e.line(&format!("{} {}, {}", m, rn(dr, bits), ob));
    crate::panic_rt::emit_checked_tail(e, op, ty, crate::panic_rt::overflow_condition(ty), msg, site, &|e: &mut Emitter| {
        // rcx first: `b` still lives where it did, the operation touched
        // only `dr`.
        ra.load_ext(e, "rcx", b, ty, 64);
        // and `a` back out of the result -- the one thing the stack rescue
        // of round 72 was really for.
        e.line(&format!("mov rdx, {}", dr));
        let inv = if op == BinOp::Add { "sub" } else { "add" };
        e.line(&format!("{} {}, {}", inv, rn("rdx", bits), rn("rcx", bits)));
        if bits < 64 {
            if bits == 32 {
                if ty.signed() {
                    e.line("movsxd rdx, edx");
                } else {
                    e.line("mov edx, edx");
                }
            } else {
                let ext = if ty.signed() { "movsx" } else { "movzx" };
                e.line(&format!("{} rdx, {}", ext, rn("rdx", bits)));
            }
        }
    });
    true
}

/// **ROUND 72** -- `+% -% *%` (wrapping) and `+| -| *|` (saturating), SPEC
/// section 13 item L9, register allocator aware path. Mirrors
/// `codegen_x86.rs::emit_wrap_sat` instruction for instruction; the two
/// exist separately because the two backends load operands through
/// different APIs (`ra.load_ext` here, the free function `load_ext` there)
/// and neither can call into the other's private frame representation.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_wrap_sat_ra(
    e: &mut Emitter,
    ra: &Ra,
    kind: crate::fir::WrapSatKind,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    if kind == crate::fir::WrapSatKind::Wrap {
        // Bit for bit the unchecked path: wrapping on overflow is exactly
        // what plain two's complement arithmetic already means.
        return emit_bin(e, ra, op, ty, a, b, d);
    }
    let bits = ty.bits();
    ra.load_ext(e, "rax", a, ty, 64);
    ra.load_ext(e, "rcx", b, ty, 64);
    e.line("push rax");
    e.line("push rcx");
    match op {
        BinOp::Add => e.line(&format!("add {}, {}", rn("rax", bits), rn("rcx", bits))),
        BinOp::Sub => e.line(&format!("sub {}, {}", rn("rax", bits), rn("rcx", bits))),
        // 8 bit has no two operand `imul` (see panic_rt.rs::emit_checked_bin).
        BinOp::Mul if ty.signed() && bits == 8 => e.line("imul cl"),
        BinOp::Mul if ty.signed() => {
            e.line(&format!("imul {}, {}", rn("rax", bits), rn("rcx", bits)))
        }
        BinOp::Mul => e.line(&format!("mul {}", rn("rcx", bits))),
        _ => return Err("internal error: wrap/sat only defined for + - *".to_string()),
    }
    // Same reasoning as panic_rt.rs::emit_checked_bin: unsigned overflow
    // is a CF condition for every one of + - *, not only Mul -- `200u8 +
    // 100u8` sets CF but leaves OF clear (as i8 the sum still fits), so an
    // `Add`/`Sub` clamp gated on OF alone silently returned the wrapped
    // value instead of saturating (round 72's own bug, found testing
    // `+|` on `u8`).
    let jcc = if ty.signed() { "jo" } else { "jc" };
    // ROUND 72, second pass: unique per FUNCTION, not per value number --
    // see codegen_x86.rs::emit_wrap_sat for the collision this replaces.
    let uid = site.next();
    let clamp = format!(".Lsatclamp{}", uid);
    let done = format!(".Lsatdone{}", uid);
    e.line(&format!("{} {}", jcc, clamp));
    // Success: the two rescued words are not needed again, drop them.
    e.line("add rsp, 16");
    e.line(&format!("jmp {}", done));
    e.raw(&format!("{}:", clamp));
    // Recover the two ORIGINAL operands for the sign tests below.
    e.line("pop rcx");
    e.line("pop rax");
    let (min_lit, max_lit): (i128, i128) = match ty {
        FTy::I8 => (i8::MIN as i128, i8::MAX as i128),
        FTy::I16 => (i16::MIN as i128, i16::MAX as i128),
        FTy::I32 => (i32::MIN as i128, i32::MAX as i128),
        FTy::I64 => (i64::MIN as i128, i64::MAX as i128),
        FTy::U8 => (0, u8::MAX as i128),
        FTy::U16 => (0, u16::MAX as i128),
        FTy::U32 => (0, u32::MAX as i128),
        _ => (0, u64::MAX as i128),
    };
    if !ty.signed() {
        if op == BinOp::Sub {
            e.line(&format!("mov rax, {}", min_lit as u64));
        } else {
            e.line(&format!("mov rax, {}", max_lit as u64));
        }
    } else {
        match op {
            BinOp::Add => {
                e.line("cmp rax, 0");
                e.line(&format!("mov rax, {}", max_lit));
                e.line(&format!("mov rdx, {}", min_lit));
                e.line("cmovl rax, rdx");
            }
            BinOp::Sub => {
                e.line("cmp rcx, 0");
                e.line(&format!("mov rax, {}", min_lit));
                e.line(&format!("mov rdx, {}", max_lit));
                e.line("cmovl rax, rdx");
            }
            BinOp::Mul => {
                e.line("xor rax, rcx");
                e.line("cmp rax, 0");
                e.line(&format!("mov rax, {}", max_lit));
                e.line(&format!("mov rdx, {}", min_lit));
                e.line("cmovl rax, rdx");
            }
            _ => unreachable!("guarded above"),
        }
    }
    e.raw(&format!("{}:", done));
    ra.store_dst(e, d, "rax");
    Ok(())
}
