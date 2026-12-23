// SPDX-License-Identifier: MPL-2.0
//! Floating-point instructions (scalar SSE).

use super::*;

pub(super) fn emit_float_const(e: &mut Emitter, ra: &Ra, i: &Inst, c: &i128) -> Result<(), String> {
    let ty = i.ty;
    // ROUND XMM3: the bit pattern via `rax` -- SSE has no form
    // with an immediate constant. If the value lies in its slot,
    // writing it as an integer suffices.
    let d = i.dst.ok_or("internal error: const without target")?;
    let single = ty == FTy::F32;
    let bits = ty.truncate(*c) as i64;
    if ra.a.fconst.contains_key(&d) {
        return Ok(()); // steht in `.rodata` (fpool.rs)
    }
    if let Some(r) = ra.fp_hand.get(&d) {
        if bits == 0 {
            e.line(&format!("xorps {}, {}", r, r));
        } else if single {
            e.line(&format!("mov eax, {}", bits as u32));
            e.line(&format!("movd {}, eax", r));
        } else {
            e.line(&format!("mov rax, {}", bits));
            e.line(&format!("movq {}, rax", r));
        }
        return Ok(());
    }
    match ra.a.loc(d) {
        Loc::Reg(r) => {
            if bits == 0 {
                e.line(&format!("xorps {}, {}", r, r));
            } else if single {
                e.line(&format!("mov eax, {}", bits as u32));
                e.line(&format!("movd {}, eax", r));
            } else {
                e.line(&format!("mov rax, {}", bits));
                e.line(&format!("movq {}, rax", r));
            }
        }
        Loc::Slot(off) => {
            if single {
                e.line(&format!("mov dword ptr [rbp-{}], {}", off, bits as u32));
            } else {
                e.line(&format!("mov rax, {}", bits));
                e.line(&format!("mov qword ptr [rbp-{}], rax", off));
            }
        }
    }
    Ok(())
}

pub(super) fn emit_float_copy(e: &mut Emitter, ra: &Ra, i: &Inst, src: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: copy without target")?;
    let single = ty == FTy::F32;
    // ROUND TEMPO 6: do NOT ask `place()`, but ask
    // `fpo()` -- a constant from the pool has no slot at all,
    // but stands in `.rodata`.
    let o = ra.fpo(*src, single);
    match (ra.a.loc(d), is_xmm_reg(&o)) {
        (Loc::Reg(r), _) => ra.fp_into(e, r, *src, single),
        (Loc::Slot(_), true) => ra.fp_out(e, d, &o, single),
        (Loc::Slot(_), false) => {
            ra.fp_into(e, "xmm0", *src, single);
            ra.fp_out(e, d, "xmm0", single);
        }
    }
    Ok(())
}

pub(super) fn emit_float_cell_load(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val) -> Result<(), String> {
    let ty = i.ty;
    // ROUND XMM3: the cell lies in an INTEGER register (there
    // stands the bit pattern). From there into an `xmm` it goes with `movq`/
    // `movd` -- without the detour through memory.
    let d = i.dst.ok_or("internal error: load without target")?;
    if ra.a.alias.contains_key(&d) {
        return Ok(());
    }
    let (cr, _) = ra.a.cell(*addr).ok_or("internal error: cell lost")?;
    let single = ty == FTy::F32;
    // ROUND TEMPO 2: if the cell itself lies in an `xmm`, loading is
    // only a copy -- often not even that, because
    // `fp_out` omits it when destination and source are the same register.
    // Before, there stood here ALWAYS `movd`/`movq` through an
    // integer register.
    if is_xmm(cr) {
        ra.fp_out(e, d, cr, single);
        return Ok(());
    }
    let w = ra.fp_work(d);
    if single {
        e.line(&format!("movd {}, {}", w, rn(cr, 32)));
    } else {
        e.line(&format!("movq {}, {}", w, cr));
    }
    ra.fp_out(e, d, w, single);
    Ok(())
}

pub(super) fn emit_float_cell_store(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val, val: &Val) -> Result<(), String> {
    let ty = i.ty;
    let (cr, _) = ra.a.cell(*addr).ok_or("internal error: cell lost")?;
    let single = ty == FTy::F32;
    // ROUND TEMPO 2: cell in an `xmm` -- writing is a
    // copy into this register (`fp_into` omits it if the
    // value already lies there).
    if is_xmm(cr) {
        ra.fp_into(e, cr, *val, single);
        return Ok(());
    }
    let o = ra.fpo(*val, single);
    let q = if is_xmm(&o) {
        o
    } else {
        ra.fp_into(e, "xmm0", *val, single);
        "xmm0".to_string()
    };
    if single {
        e.line(&format!("movd {}, {}", rn(cr, 32), q));
    } else {
        e.line(&format!("movq {}, {}", cr, q));
    }
    Ok(())
}

pub(super) fn emit_float_load(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: load without target")?;
    if ra.a.alias.contains_key(&d) {
        return Ok(());
    }
    let single = ty == FTy::F32;
    let mem = ra.addr_mem(e, *addr);
    let w = ra.fp_work(d);
    e.line(&format!(
        "{} {}, {} ptr {}",
        if single { "movss" } else { "movsd" },
        w,
        if single { "dword" } else { "qword" },
        mem
    ));
    ra.fp_out(e, d, w, single);
    Ok(())
}

pub(super) fn emit_float_store(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val, val: &Val) -> Result<(), String> {
    let ty = i.ty;
    let single = ty == FTy::F32;
    let o = ra.fpo(*val, single);
    let source = if is_xmm(&o) {
        o
    } else {
        ra.fp_into(e, "xmm0", *val, single);
        "xmm0".to_string()
    };
    let mem = ra.addr_mem(e, *addr);
    e.line(&format!(
        "{} {} ptr {}, {}",
        if single { "movss" } else { "movsd" },
        if single { "dword" } else { "qword" },
        mem,
        source
    ));
    Ok(())
}

pub(super) fn emit_float_compare(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    op: &CmpOp,
    oty: &FTy,
    a: &Val,
    b: &Val,
) -> Result<(), String> {
    // ROUND XMM3 -- the floating-point comparison, on the same pattern
    // as in the basic path: `ucomiss`/`ucomisd` set CF/ZF like an
    // UNSIGNED comparison, and for `<`/`<=` the operands are
    // swapped, instead of calculating with the parity bit afterwards.
    let d = i.dst.ok_or("internal error: comparison without target")?;
    let single = *oty == FTy::F32;
    let swap = matches!(op, CmpOp::Lt | CmpOp::Le);
    let (first, second) = if swap { (*b, *a) } else { (*a, *b) };
    ra.fp_into(e, "xmm0", first, single);
    let o2 = ra.fpo(second, single);
    e.line(&format!("{} xmm0, {}", if single { "ucomiss" } else { "ucomisd" }, o2));
    let cc = match op {
        CmpOp::Eq => "sete",
        CmpOp::Ne => "setne",
        CmpOp::Lt | CmpOp::Gt => "seta",
        CmpOp::Le | CmpOp::Ge => "setae",
    };
    e.line(&format!("{} al", cc));
    // NaN is comparable with nothing, not even with itself:
    // `ucomis*` then sets ZF AND PF. `sete` alone would see NaN == NaN
    // as true, `setne` would see NaN != NaN as false -- both
    // the wrong way round. The parity bit corrects exactly this case.
    if matches!(op, CmpOp::Eq) {
        e.line("setnp cl");
        e.line("and al, cl");
    }
    if matches!(op, CmpOp::Ne) {
        e.line("setp cl");
        e.line("or al, cl");
    }
    match ra.a.loc(d) {
        Loc::Reg(dr) => e.line(&format!("movzx {}, al", rn(dr, 32))),
        Loc::Slot(_) => {
            e.line("movzx eax, al");
            ra.store_dst(e, d, "rax");
        }
    }
    Ok(())
}

// ROUND XMM4 -- sign reversal of a floating-point number: the sign is
// ONE bit. `neg` would read the bit pattern as two's complement, so
// only bit 31 or 63 is flipped. The mask comes via `rax` into a
// scratch register (`xmm1`); SSE has no form with a constant.
pub(super) fn emit_float_neg(e: &mut Emitter, ra: &Ra, i: &Inst, x: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: unary operation without target")?;
    let single = ty == FTy::F32;
    let target = ra.fp_work(d);
    // The mask first -- it lies in `xmm1`, the scratch register of the
    // calculation.
    if single {
        e.line("mov eax, -2147483648");
        e.line("movd xmm1, eax");
    } else {
        e.line("mov rax, -9223372036854775808");
        e.line("movq xmm1, rax");
    }
    if crate::target::avx() && std::env::var_os("FIRN_NO_VEX3").is_none() {
        // ROUND TEMPO 2: three-operand form -- the source stays
        // standing, the result goes directly into the destination.
        let ox = ra.fpo(*x, single);
        let src = if is_xmm(&ox) {
            ox
        } else {
            ra.fp_into(e, "xmm0", *x, single);
            "xmm0".to_string()
        };
        e.line(&format!(
            "{} {}, {}, xmm1",
            if single { "vxorps" } else { "vxorpd" },
            target,
            src
        ));
    } else {
        ra.fp_into(e, target, *x, single);
        e.line(&format!(
            "{} {}, xmm1",
            if single { "xorps" } else { "xorpd" },
            target
        ));
    }
    ra.fp_out(e, d, target, single);
    Ok(())
}

// ROUND RFAST -- the square root: one SSE instruction, computed in
// `xmm0` like the base path does (`codegen_x86.rs`). Correctly rounded,
// no partial-register dependency: `xmm0` is fully written by the load.
pub(super) fn emit_float_sqrt(e: &mut Emitter, ra: &Ra, i: &Inst, x: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: unary operation without target")?;
    let single = ty == FTy::F32;
    // Computed IN the target's own register when it has one (copy in, `sqrtsd w, w`): the
    // result needs no copy out of `xmm0`, and `w, w` keeps the register fully written first.
    let w = ra.fp_work(d);
    ra.fp_into(e, w, *x, single);
    e.line(&format!("{} {}, {}", if single { "sqrtss" } else { "sqrtsd" }, w, w));
    ra.fp_out(e, d, w, single);
    Ok(())
}

// ROUND RFAST -- `__bits` / `__f64_from_bits` / `__f32_from_bits`: the
// bit pattern changes the register class, nothing else. The target
// type is the instruction type, the source keeps its own (same width).
pub(super) fn emit_bit_pattern(e: &mut Emitter, ra: &Ra, i: &Inst, x: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: unary operation without target")?;
    let single = ty.bits() <= 32;
    if ra.f.val_ty(*x).is_float() {
        // float -> integer: `movq rax, xmm0` / `movd eax, xmm0` (the
        // 32-bit form clears the upper half of `rax`).
        ra.fp_into(e, "xmm0", *x, single);
        e.line(if single { "movd eax, xmm0" } else { "movq rax, xmm0" });
        ra.store_dst(e, d, "rax");
    } else {
        // integer -> float
        ra.load_full(e, "rax", *x);
        if single {
            e.line("movd xmm0, eax");
        } else {
            e.line("movq xmm0, rax");
        }
        ra.fp_out(e, d, "xmm0", single);
    }
    Ok(())
}

pub(super) fn emit_float_conversion(e: &mut Emitter, ra: &Ra, i: &Inst, src: &Val, from: &FTy) -> Result<(), String> {
    let ty = i.ty;
    // ROUND XMM3 -- the conversions, word for word as in the basic path,
    // only with the operands of the allocation. `xmm0` is the
    // scratch register; it is never handed out as a home.
    let d = i.dst.ok_or("internal error: conversion without target")?;
    if ty.is_float() && from.is_float() {
        if ty == *from {
            // Same width: the bit pattern travels unchanged.
            let single = ty == FTy::F32;
            ra.fp_into(e, "xmm0", *src, single);
            ra.fp_out(e, d, "xmm0", single);
            return Ok(());
        }
        ra.fp_into(e, "xmm0", *src, *from == FTy::F32);
        e.line(if ty == FTy::F64 { "cvtss2sd xmm0, xmm0" } else { "cvtsd2ss xmm0, xmm0" });
        ra.fp_out(e, d, "xmm0", ty == FTy::F32);
        return Ok(());
    }
    if ty.is_float() {
        // Integer -> floating point. The source is brought to 64 bits;
        // `cvtsi2ss/sd` reads signed.
        // An `i64` that already sits in a register is read from there: no copy to `rax`.
        let direct = match ra.a.place(*src) {
            Loc::Reg(r) if *from == FTy::I64 && ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() => Some(r),
            _ => None,
        };
        let srcreg = match direct {
            Some(r) => r,
            None => {
                ra.load_ext(e, "rax", *src, *from, 64);
                "rax"
            }
        };
        let w = ra.fp_work(d);
        e.line(&format!(
            "{} {}, {}",
            if ty == FTy::F32 { "cvtsi2ss" } else { "cvtsi2sd" },
            w,
            srcreg
        ));
        ra.fp_out(e, d, w, ty == FTy::F32);
        return Ok(());
    }
    // Floating point -> integer, truncating towards zero (as in C).
    ra.fp_into(e, "xmm0", *src, *from == FTy::F32);
    e.line(if *from == FTy::F32 { "cvttss2si rax, xmm0" } else { "cvttsd2si rax, xmm0" });
    match ra.a.loc(d) {
        Loc::Reg(r) => {
            if r != "rax" {
                e.line(&format!("mov {}, rax", r));
            }
        }
        Loc::Slot(_) => ra.store_dst(e, d, "rax"),
    }
    Ok(())
}
