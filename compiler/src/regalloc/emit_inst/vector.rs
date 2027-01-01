// SPDX-License-Identifier: MPL-2.0
//! Vector (`v128`) instructions on the register path.

use super::*;

/// Mnemonic of the vector instructions with two register operands
/// (some of them additionally carry an immediate).
fn binary_mnemonic(kind: crate::simd::SimdKind) -> Option<&'static str> {
    use crate::simd::SimdKind as K;
    Some(match kind {
        K::AddF32 => "addps",
        K::SubF32 => "subps",
        K::MulF32 => "mulps",
        K::CmpLtF32 => "cmpltps",
        K::CmpLeF32 => "cmpleps",
        K::CmpNltF32 => "cmpnltps",
        K::CmpGt32 => "pcmpgtd",
        K::And => "pand",
        // `pandn d, s` calculates `~d & s` -- the FIRST operand
        // is the negated one, exactly as in the basic path.
        K::AndNot => "pandn",
        K::Or => "por",
        K::Xor => "pxor",
        K::Add32 => "paddd",
        K::Sub32 => "psubd",
        K::Sub64 => "psubq",
        K::UnpackLo32 => "punpckldq",
        K::UnpackHi32 => "punpckhdq",
        K::UnpackLo8 => "punpcklbw",
        K::UnpackHi8 => "punpckhbw",
        K::MulLo16 => "pmullw",
        K::Add16 => "paddw",
        K::Sub16 => "psubw",
        K::Packus16 => "packuswb",
        K::MinF32 => "minps",
        K::MaxF32 => "maxps",
        K::DivF32 => "divps",
        K::AddF64 => "addpd",
        K::SubF64 => "subpd",
        K::MulF64 => "mulpd",
        K::DivF64 => "divpd",
        K::MinU8 => "pminub",
        K::MaxU8 => "pmaxub",
        K::MulLo32 => "pmulld",
        K::AddSatU8 => "paddusb",
        K::SubSatU8 => "psubusb",
        K::UnpackLo64 => "punpcklqdq",
        K::UnpackHi64 => "punpckhqdq",
        K::UnpackLo16 => "punpcklwd",
        K::UnpackHi16 => "punpckhwd",
        K::Add64 => "paddq",
        K::Add8 => "paddb",
        K::Packs32 => "packssdw",
        K::Packus32 => "packusdw",
        K::Packs16 => "packsswb",
        K::MinI16 => "pminsw",
        K::MaxI16 => "pmaxsw",
        K::MinI32 => "pminsd",
        K::MaxI32 => "pmaxsd",
        K::CmpEq8 => "pcmpeqb",
        K::CmpEq16 => "pcmpeqw",
        K::MulHi16 => "pmulhw",
        K::SadU8 => "psadbw",
        K::MaddUbs => "pmaddubsw",
        K::MaddWd => "pmaddwd",
        K::ShufF32 => "shufps",
        K::ShuffleB => "pshufb",
        K::AlignR => "palignr",
        K::Blend16 => "pblendw",
        K::Pclmul => "pclmulqdq",
        _ => return None,
    })
}

/// `m a, b` and `m b, a` give the same lanes.
pub(super) fn commutes(kind: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        kind,
        K::Add8 | K::Add16 | K::Add32 | K::Add64 | K::And | K::Or | K::Xor | K::AddF32 | K::MulF32 | K::AddF64 | K::MulF64
    )
}

fn emit_vector_binary(e: &mut Emitter, ra: &Ra, i: &Inst, kind: crate::simd::SimdKind, args: &[Val], imm: Option<u8>) -> Result<(), String> {
    let m = binary_mnemonic(kind).ok_or("internal error: no vector instruction of two operands")?;
    let d = i.dst.ok_or("internal error: vector arithmetic without target")?;
    // The immediate, where there is one, follows the operands.
    let tail = imm.map_or(String::new(), |k| format!(", {}", k));
    let w = ra.v_work(d);
    if crate::target::avx() {
        let sa = ra.v_reg(e, args[0], "xmm0");
        let sb = ra.vo(args[1]);
        e.line(&format!("v{} {}, {}, {}{}", m, w, sa, sb, tail));
        ra.v_out(e, d, w);
    } else {
        // If the second operand lies in the destination register, the operands
        // swap where the lanes allow it; otherwise it is saved beforehand,
        // because the copy of the first would overwrite it.
        let (mut first, mut ob) = (args[0], ra.vo(args[1]));
        if is_xmm_reg(&ob) && ob == w && ra.vo(first) != w {
            if commutes(kind) {
                (first, ob) = (args[1], ra.vo(args[0]));
            } else {
                e.line(&format!("movaps xmm1, {}", ob));
                ob = "xmm1".to_string();
            }
        }
        ra.v_into(e, w, first);
        e.line(&format!("{} {}, {}{}", m, w, ob, tail));
        ra.v_out(e, d, w);
    }
    Ok(())
}

// In-place shifts by an immediate: `pslld d, imm` shifts `d` itself.
fn emit_vector_shift(e: &mut Emitter, ra: &Ra, i: &Inst, kind: &crate::simd::SimdKind, args: &[Val], imm: &u8) -> Result<(), String> {
    use crate::simd::SimdKind as K;
    let d = i.dst.ok_or("internal error: shift without target")?;
    let m = match kind {
        K::Shl32 => "pslld",
        K::Shr32 => "psrld",
        K::Shl64 => "psllq",
        K::Shr64 => "psrlq",
        K::ShlBytes => "pslldq",
        K::Srl16 => "psrlw",
        _ => "psrldq",
    };
    let w = ra.v_work(d);
    if crate::target::avx() && !matches!(kind, K::ShlBytes | K::ShrBytes) {
        let sa = ra.v_reg(e, args[0], "xmm0");
        e.line(&format!("v{} {}, {}, {}", m, w, sa, imm));
    } else {
        ra.v_into(e, w, args[0]);
        e.line(&format!("{} {}, {}", m, w, imm));
    }
    ra.v_out(e, d, w);
    Ok(())
}

// ROUND TEMPO 4 -- THE VECTOR INSTRUCTIONS THAT THIS PATH EMITS ITSELF.
//
// The calculation is done in the destination register if the value has one, otherwise in
// `xmm0`; `xmm1` is the second scratch register. Loading and writing
// is done with `movdqu` (the pointer comes from the program and promises
// no alignment), between register and slot with `movaps` (the
// slot IS aligned, see `layout`).
pub(super) fn emit_vector(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    kind: &crate::simd::SimdKind,
    args: &[Val],
    imm: &u8,
) -> Result<(), String> {
    use crate::simd::SimdKind as K;
    if binary_mnemonic(*kind).is_some() {
        let tail = matches!(kind, K::ShufF32 | K::AlignR | K::Blend16 | K::Pclmul).then_some(*imm);
        return emit_vector_binary(e, ra, i, *kind, args, tail);
    }
    match kind {
        K::Load => {
            let d = i.dst.ok_or("internal error: v128 load without target")?;
            let mem = ra.addr_mem(e, args[0]);
            let w = ra.v_work(d);
            e.line(&format!("movdqu {}, xmmword ptr {}", w, mem));
            ra.v_out(e, d, w);
        }
        K::Store => {
            // FIRST the value into the scratch register, THEN the address --
            // `addr_mem` may use `rax`/`rcx`, that disturbs no xmm.
            let q = ra.v_reg(e, args[1], "xmm0");
            let mem = ra.addr_mem(e, args[0]);
            e.line(&format!("movdqu xmmword ptr {}, {}", mem, q));
        }
        // ROUND TEMPO 7: only the lower half.
        K::Store64 => {
            let q = ra.v_reg(e, args[1], "xmm0");
            let mem = ra.addr_mem(e, args[0]);
            e.line(&format!("movlps qword ptr {}, {}", mem, q));
        }
        K::Zero => {
            let d = i.dst.ok_or("internal error: v128 zero without target")?;
            let w = ra.v_work(d);
            e.line(&format!("xorps {}, {}", w, w));
            ra.v_out(e, d, w);
        }
        // R557: a vector built from two 64-bit integers (constants such
        // as sign masks). Without this the whole function fell back to
        // the base path. `movq` clears the upper half, so a zero high
        // word needs no second step; two equal words use one copy.
        K::FromU64 => {
            let d = i.dst.ok_or("internal error: from_u64 without target")?;
            let w = ra.v_work(d);
            ra.load_full(e, "rax", args[0]);
            e.line(&format!("movq {}, rax", w));
            if args[1] == args[0] {
                e.line(&format!("punpcklqdq {}, {}", w, w));
            } else {
                ra.load_full(e, "rax", args[1]);
                e.line("movq xmm1, rax");
                e.line(&format!("punpcklqdq {}, xmm1", w));
            }
            ra.v_out(e, d, w);
        }
        // RUNDE TEMPO 5: die einstelligen Wandlungen.
        K::TruncF32I32 | K::CvtI32F32 | K::SqrtF32 | K::RcpF32 | K::RsqrtF32 => {
            let d = i.dst.ok_or("internal error: conversion without target")?;
            let m = match kind {
                K::TruncF32I32 => "cvttps2dq",
                K::CvtI32F32 => "cvtdq2ps",
                K::SqrtF32 => "sqrtps",
                K::RcpF32 => "rcpps",
                _ => "rsqrtps",
            };
            let sa = ra.v_reg(e, args[0], "xmm1");
            let w = ra.v_work(d);
            e.line(&format!("{} {}, {}", m, w, sa));
            ra.v_out(e, d, w);
        }
        K::Shl32 | K::Shr32 | K::Shl64 | K::Shr64 | K::ShlBytes | K::ShrBytes | K::Srl16 => {
            emit_vector_shift(e, ra, i, kind, args, imm)?
        }
        K::Shuffle32 => {
            let d = i.dst.ok_or("internal error: shuffle without target")?;
            let sa = ra.v_reg(e, args[0], "xmm1");
            let w = ra.v_work(d);
            e.line(&format!("pshufd {}, {}, {}", w, sa, imm));
            ra.v_out(e, d, w);
        }
        _ => return Err("internal error: unexpected vector instruction".to_string()),
    }
    Ok(())
}

// ROUND TEMPO 4: a whole vector from memory and back.
// `movdqu`, because the address comes from the program (an `alloca`
// of four `f32` is only four-fold aligned).
pub(super) fn emit_vector_load(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: load without target")?;
    let mem = ra.addr_mem(e, *addr);
    let w = ra.v_work(d);
    e.line(&format!("movdqu {}, xmmword ptr {}", w, mem));
    ra.v_out(e, d, w);
    Ok(())
}

pub(super) fn emit_vector_store(e: &mut Emitter, ra: &Ra, addr: &Val, val: &Val) -> Result<(), String> {
    let q = ra.v_reg(e, *val, "xmm0");
    let mem = ra.addr_mem(e, *addr);
    e.line(&format!("movdqu xmmword ptr {}, {}", mem, q));
    Ok(())
}

// ROUND TEMPO 4: a copy of a vector value (comes from the
// resolution of the `phi` nodes).
pub(super) fn emit_vector_copy(e: &mut Emitter, ra: &Ra, i: &Inst, src: &Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: copy without target")?;
    match (ra.a.loc(d), ra.a.place(*src)) {
        (Loc::Reg(r), _) => ra.v_into(e, r, *src),
        (Loc::Slot(_), Loc::Reg(sr)) => ra.v_out(e, d, sr),
        (Loc::Slot(_), Loc::Slot(_)) => {
            ra.v_into(e, "xmm0", *src);
            ra.v_out(e, d, "xmm0");
        }
    }
    Ok(())
}

// ROUND 82: only the three vector instructions with a SCALAR result
// reach this path (`supported()` keeps the rest away). They compute in
// rax/rcx, which are never the home of a value here.
pub(super) fn emit_vector_to_scalar(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    kind: &crate::simd::SimdKind,
    args: &[Val],
) -> Result<(), String> {
    match kind {
        crate::simd::SimdKind::Crc32U8 => {
            let d = i.dst.ok_or("internal error: crc32 without target")?;
            ra.load_full(e, "rax", args[0]);
            ra.load_full(e, "rcx", args[1]);
            e.line("crc32 eax, cl");
            ra.store_dst(e, d, "rax");
        }
        crate::simd::SimdKind::Crc32U64 => {
            let d = i.dst.ok_or("internal error: crc32 without target")?;
            ra.load_full(e, "rax", args[0]);
            ra.load_full(e, "rcx", args[1]);
            e.line("crc32 rax, rcx");
            ra.store_dst(e, d, "rax");
        }
        crate::simd::SimdKind::Ctz64 | crate::simd::SimdKind::Clz64 | crate::simd::SimdKind::MulHi64 => {
            let d = i.dst.ok_or("internal error: scalar intrinsic without target")?;
            for (reg, arg) in ["rax", "rcx"].iter().zip(args) {
                ra.load_full(e, reg, *arg);
            }
            crate::simd_scalar::emit(e, kind);
            ra.store_dst(e, d, "rax");
        }
        crate::simd::SimdKind::CpuFeatures => {
            let d = i.dst.ok_or("internal error: cpu_features without target")?;
            crate::simd::emit_cpuid_pub(e);
            ra.store_dst(e, d, "rax");
        }
        // TEMPO 15: one lane as an integer. `vec2reg.rs` makes lane 0
        // behind a `pshufd` (`movd`) and 16-bit lanes (`pextrw`), both
        // SSE2; the other lanes go through xmm0, as on the base path. Straight into the target register when it has one.
        crate::simd::SimdKind::GetU64 => {
            let d = i.dst.ok_or("internal error: get_u64 without target")?;
            let q = ra.v_reg(e, args[0], "xmm0");
            let imm = match &i.op {
                Op::Simd { imm, .. } => *imm,
                _ => 0,
            };
            let t = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            crate::simd::emit_get_u64(e, t, &q, imm);
            if t == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 => {
            let d = i.dst.ok_or("internal error: get_u32 without target")?;
            let q = ra.v_reg(e, args[0], "xmm0");
            let imm = match &i.op {
                Op::Simd { imm, .. } => *imm,
                _ => 0,
            };
            let t = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            if *kind == crate::simd::SimdKind::GetU16 {
                e.line(&format!("pextrw {}, {}, {}", rn(t, 32), q, imm));
            } else {
                crate::simd::emit_get_u32(e, &rn(t, 32), &q, imm);
            }
            if t == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        crate::simd::SimdKind::MoveMaskF32 | crate::simd::SimdKind::MoveMaskF64 | crate::simd::SimdKind::MoveMask8 => {
            let d = i.dst.ok_or("internal error: movemask without target")?;
            let q = ra.v_reg(e, args[0], "xmm0");
            let m = match kind {
                crate::simd::SimdKind::MoveMaskF32 => "movmskps",
                crate::simd::SimdKind::MoveMaskF64 => "movmskpd",
                _ => "pmovmskb",
            };
            e.line(&format!("{} eax, {}", m, q));
            ra.store_dst(e, d, "rax");
        }
        _ => return Err("internal error: v128 reached the register path".to_string()),
    }
    Ok(())
}
