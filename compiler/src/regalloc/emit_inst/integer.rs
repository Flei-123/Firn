// SPDX-License-Identifier: MPL-2.0
//! Integer constants, arithmetic, comparisons, conversions and copies.

use super::*;

pub(super) fn emit_const(e: &mut Emitter, ra: &Ra, i: &Inst, c: &i128) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: const without target")?;
    if ra.a.imm(d).is_some() {
        return Ok(()); // stands as immediate at every use site
    }
    let val = ty.truncate(*c) as i64;
    match ra.a.loc(d) {
        Loc::Reg(r) => {
            if val == 0 {
                e.line(&format!("xor {}, {}", rn(r, 32), rn(r, 32)));
            } else {
                e.line(&format!("mov {}, {}", r, val));
            }
        }
        Loc::Slot(_) => {
            if val == 0 {
                e.line("xor eax, eax");
            } else {
                e.line(&format!("mov rax, {}", val));
            }
            ra.store_dst(e, d, "rax");
        }
    }
    Ok(())
}

pub(super) fn emit_binary(e: &mut Emitter, ra: &Ra, i: &Inst, op: &BinOp, x: &Val, y: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: binary operation without target")?;
    // ROUND TEMPO 3: the sum WITH scaling -- one `lea`.
    if let Some((br, ir, fact)) = ra.scale.get(&d).copied() {
        let target = match ra.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "rax",
        };
        e.line(&format!("lea {}, [{}+{}*{}]", target, br, ir, fact));
        if matches!(ra.a.loc(d), Loc::Slot(_)) {
            ra.store_dst(e, d, "rax");
        }
        return Ok(());
    }
    // Round 51: address computation that sits in the following memory
    // access (`add` as address forming, `shl`/`mul` as scaling of the index).
    if let Some(src) = ra.preloader.get(&d).copied() {
        // Of the computation only filling the register is left.
        if let Loc::Reg(r) = ra.a.loc(d) {
            ra.load_full(e, r, src);
            return Ok(());
        }
    }
    if ra.offset.contains_key(&d) || ra.skipped.contains(&d) {
        return Ok(()); // is read nowhere else
    }
    emit_bin(e, ra, *op, ty, *x, *y, d)?;
    Ok(())
}

pub(super) fn emit_compare(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    op: &CmpOp,
    oty: &FTy,
    a: &Val,
    b: &Val,
) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: comparison without target")?;
    let bits = oty.bits().max(8);
    let oa = ra.opnd_w(*a, bits);
    let ob = ra.opnd_w(*b, bits);
    // `cmp` tolerates at most one memory operand and no immediate on
    // the left.
    if ra.a.imm(*a).is_some() || (oa.contains('[') && ob.contains('[')) {
        ra.load_full(e, "rax", *a);
        e.line(&format!("cmp {}, {}", rn("rax", bits), ob));
    } else {
        e.line(&format!("cmp {}, {}", oa, ob));
    }
    let signed = oty.signed();
    let cc = match (op, signed) {
        (CmpOp::Eq, _) => "sete",
        (CmpOp::Ne, _) => "setne",
        (CmpOp::Lt, true) => "setl",
        (CmpOp::Lt, false) => "setb",
        (CmpOp::Le, true) => "setle",
        (CmpOp::Le, false) => "setbe",
        (CmpOp::Gt, true) => "setg",
        (CmpOp::Gt, false) => "seta",
        (CmpOp::Ge, true) => "setge",
        (CmpOp::Ge, false) => "setae",
    };
    e.line(&format!("{} al", cc));
    // widen directly into the target register — `rax` is never handed
    // out, which is why `al` is always free here.
    match ra.a.loc(d) {
        Loc::Reg(dr) => e.line(&format!("movzx {}, al", rn(dr, 32))),
        Loc::Slot(_) => {
            e.line("movzx eax, al");
            ra.store_dst(e, d, "rax");
        }
    }
    Ok(())
}

pub(super) fn emit_bswap(e: &mut Emitter, ra: &Ra, i: &Inst, x: &Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: unary operation without target")?;
    match ra.a.loc(d) {
        Loc::Reg(r) => {
            ra.load_full(e, r, *x);
            e.line(&format!("bswap {}", rn(r, 32)));
        }
        Loc::Slot(_) => {
            ra.load_full(e, "rax", *x);
            e.line("bswap eax");
            ra.store_dst(e, d, "rax");
        }
    }
    Ok(())
}

pub(super) fn emit_unary(e: &mut Emitter, ra: &Ra, i: &Inst, op: &UnOp, x: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: unary operation without target")?;
    let bits = if ty.bits() > 32 { 64 } else { 32 };
    if matches!(op, UnOp::Sqrt | UnOp::Bits) {
        // `Sqrt` on a non-float and the like: no such FIR is produced
        // (sema rejects it), and the two valid forms are matched above.
        return Err("internal error: sqrt/bits of an unexpected type".into());
    }
    ra.load_full(e, "rax", *x);
    match op {
        UnOp::Neg => e.line(&format!("neg {}", rn("rax", bits))),
        UnOp::Sqrt | UnOp::Bits | UnOp::Bswap => unreachable!(),
        UnOp::Not => {
            if ty == FTy::Bool {
                e.line("xor eax, 1");
            } else {
                e.line(&format!("not {}", rn("rax", bits)));
            }
        }
    }
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_conversion(e: &mut Emitter, ra: &Ra, i: &Inst, src: &Val, from: &FTy) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: conversion without target")?;
    if ty == FTy::Bool {
        let bits = from.bits().max(8);
        let o = ra.opnd_w(*src, bits);
        e.line(&format!("cmp {}, 0", o));
        e.line("setne al");
        e.line("movzx eax, al");
    } else if let Loc::Reg(dr) = ra.a.loc(d) {
        // ROUND SPEED -- straight into the target register.
        //
        // Every conversion used to go `mov rax, <src>` and then
        // `mov <dst>, rax`, two instructions for what is one move
        // or one `movzx`. `Op::Load` has taken the direct route
        // since round 51; the conversion right next to it did not.
        // `bench/firn/bytecount.fi`, the fill loop, had
        // `mov r10, rax / mov rax, r10 / mov r11, rax` in it --
        // three moves where one belongs.
        //
        // Reading the source and writing the target in one
        // instruction is safe even when they are the same register:
        // x86 reads the operands before it writes the result, and
        // `load_ext` emits nothing at all when source and target
        // already agree.
        ra.load_ext(e, dr, *src, *from, 64);
        return Ok(());
    } else {
        ra.load_ext(e, "rax", *src, *from, 64);
    }
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_select(e: &mut Emitter, ra: &Ra, i: &Inst, cond: &Val, a: &Val, b: &Val) -> Result<(), String> {
    // SPEC §9.2: always `cmov`, never a jump.
    let d = i.dst.ok_or("internal error: select without target")?;
    ra.load_full(e, "rdx", *cond);
    ra.load_full(e, "rax", *b);
    ra.load_full(e, "rcx", *a);
    e.line("test dl, dl");
    e.line("cmovnz rax, rcx");
    ra.store_dst(e, d, "rax");
    Ok(())
}

// ROUND 92 -- THE INSTRUCTION THE WHOLE PHI ELIMINATION COMES DOWN TO.
//
// `phi.rs` puts one of these at the end of every predecessor of a
// block that had a phi. How much it costs is decided HERE: when the
// allocator gave both ends the same register the copy is free and
// disappears completely, when it gave them two registers it is one
// `mov`, and only when one end sits in the frame does it touch
// memory. That is why the loop counter of round 92 costs nothing
// even though FIR now writes a copy per back edge.
pub(super) fn emit_copy(e: &mut Emitter, ra: &Ra, i: &Inst, src: &Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: copy without target")?;
    // ROUND TEMPO 10: merged -- source and destination lie in the
    // same slot, the copy is a `mov [X], [X]` via `rax`.
    // For registers `load_full` does that by itself, for two
    // identical FRAME SLOTS it does not. An alias does not count: there
    // the value stands in the cell register and not in the slot.
    if ra.a.alias.get(src).is_none() && ra.a.loc(d) == ra.a.loc(*src) {
        return Ok(());
    }
    match ra.a.loc(d) {
        // Straight into its home. `load_full` writes nothing at all
        // when the value already stands there, so a copy the
        // allocator has coalesced by accident costs no instruction.
        Loc::Reg(r) => ra.load_full(e, r, *src),
        Loc::Slot(_) => {
            // register -> slot: store the register itself, no detour over `rax`
            let o = ra.opnd(*src);
            if is_reg64(&o) {
                ra.store_dst(e, d, &o);
            } else {
                ra.load_full(e, "rax", *src);
                ra.store_dst(e, d, "rax");
            }
        }
    }
    Ok(())
}
