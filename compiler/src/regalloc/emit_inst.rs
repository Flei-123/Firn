// SPDX-License-Identifier: MPL-2.0
//! Per-instruction emission.

use super::*;

pub(super) fn emit_inst(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    match &i.op {
        // ROUND TEMPO 4 -- THE VECTOR INSTRUCTIONS THAT THIS PATH EMITS ITSELF.
        //
        // The calculation is done in the destination register if the value has one, otherwise in
        // `xmm0`; `xmm1` is the second scratch register. Loading and writing
        // is done with `movdqu` (the pointer comes from the program and promises
        // no alignment), between register and slot with `movaps` (the
        // slot IS aligned, see `layout`).
        Op::Simd { kind, args, imm } if v128_ra_kind(*kind) => {
            use crate::simd::SimdKind as K;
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
                K::AddF32
                | K::SubF32
                | K::MulF32
                | K::CmpLtF32
                | K::CmpLeF32
                | K::CmpNltF32
                | K::CmpGt32
                | K::And
                | K::AndNot
                | K::Or
                | K::Xor
                | K::Add32
                | K::Sub32
                | K::UnpackLo32
                | K::UnpackHi32
                | K::UnpackLo8
                | K::UnpackHi8
                | K::MulLo16
                | K::Add16
                | K::Sub16
                | K::Packus16
                | K::MinF32
                | K::MaxF32
                | K::DivF32
                | K::MinU8
                | K::MaxU8
                | K::MulLo32
                | K::AddSatU8
                | K::SubSatU8
                | K::UnpackLo64
                | K::UnpackHi64
                | K::UnpackLo16
                | K::UnpackHi16
                | K::Add64
                | K::Add8
                | K::Packs32
                | K::Packus32
                | K::Packs16
                | K::MinI16
                | K::MaxI16
                | K::MinI32
                | K::MaxI32
                | K::CmpEq8
                | K::CmpEq16
                | K::MulHi16
                | K::ShufF32 => {
                    let d = i.dst.ok_or("internal error: vector arithmetic without target")?;
                    let m = match kind {
                        K::AddF32 => "addps",
                        K::SubF32 => "subps",
                        K::MulF32 => "mulps",
                        K::CmpLtF32 => "cmpltps",
                        K::CmpLeF32 => "cmpleps",
                        K::CmpNltF32 => "cmpnltps",
                        K::CmpGt32 => "pcmpgtd",
                        // `pandn d, s` calculates `~d & s` -- the FIRST operand
                        // is the negated one, exactly as in the basic path.
                        K::And => "pand",
                        K::AndNot => "pandn",
                        K::Or => "por",
                        K::Xor => "pxor",
                        K::Add32 => "paddd",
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
                        K::ShufF32 => "shufps",
                        _ => "psubd",
                    };
                    // `shufps` carries an 8-bit immediate after the operands.
                    let tail = if matches!(kind, K::ShufF32) {
                        format!(", {}", imm)
                    } else {
                        String::new()
                    };
                    let w = ra.v_work(d);
                    if crate::target::avx() {
                        let sa = ra.v_reg(e, args[0], "xmm0");
                        let sb = ra.vo(args[1]);
                        e.line(&format!("v{} {}, {}, {}{}", m, w, sa, sb, tail));
                        ra.v_out(e, d, w);
                    } else {
                        // If the second operand lies in the destination register, it is
                        // saved beforehand -- otherwise the copy of the first
                        // would overwrite it.
                        let mut ob = ra.vo(args[1]);
                        if is_xmm_reg(&ob) && ob == w {
                            e.line(&format!("movaps xmm1, {}", ob));
                            ob = "xmm1".to_string();
                        }
                        ra.v_into(e, w, args[0]);
                        e.line(&format!("{} {}, {}{}", m, w, ob, tail));
                        ra.v_out(e, d, w);
                    }
                }
                // In-place shifts by an immediate: `pslld d, imm` shifts `d` itself.
                K::Shl32 | K::Shr32 | K::Shl64 | K::Shr64 | K::ShlBytes | K::ShrBytes | K::Srl16 => {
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
        }
        // ROUND TEMPO 4: a whole vector from memory and back.
        // `movdqu`, because the address comes from the program (an `alloca`
        // of four `f32` is only four-fold aligned).
        Op::Load { addr } if ty == FTy::V128 => {
            let d = i.dst.ok_or("internal error: load without target")?;
            let mem = ra.addr_mem(e, *addr);
            let w = ra.v_work(d);
            e.line(&format!("movdqu {}, xmmword ptr {}", w, mem));
            ra.v_out(e, d, w);
        }
        Op::Store { addr, val } if ty == FTy::V128 => {
            let q = ra.v_reg(e, *val, "xmm0");
            let mem = ra.addr_mem(e, *addr);
            e.line(&format!("movdqu xmmword ptr {}, {}", mem, q));
        }
        // ROUND TEMPO 4: a copy of a vector value (comes from the
        // resolution of the `phi` nodes).
        Op::Copy { src } if ty == FTy::V128 => {
            let d = i.dst.ok_or("internal error: copy without target")?;
            match (ra.a.loc(d), ra.a.place(*src)) {
                (Loc::Reg(r), _) => ra.v_into(e, r, *src),
                (Loc::Slot(_), Loc::Reg(sr)) => ra.v_out(e, d, sr),
                (Loc::Slot(_), Loc::Slot(_)) => {
                    ra.v_into(e, "xmm0", *src);
                    ra.v_out(e, d, "xmm0");
                }
            }
        }
        // ROUND 82: only the three vector instructions with a SCALAR result
        // reach this path (`supported()` keeps the rest away). They compute in
        // rax/rcx, which are never the home of a value here.
        Op::Simd { kind, args, .. } => match kind {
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
            crate::simd::SimdKind::CpuFeatures => {
                let d = i.dst.ok_or("internal error: cpu_features without target")?;
                crate::simd::emit_cpuid_pub(e);
                ra.store_dst(e, d, "rax");
            }
            // TEMPO 15: one lane as an integer. `vec2reg.rs` makes lane 0
            // behind a `pshufd` (`movd`) and 16-bit lanes (`pextrw`), both
            // SSE2; lanes 1-3 of `get_u32` are `pextrd` (SSE4.1), as on the
            // base path. Straight into the target register when it has one.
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
                if imm == 0 {
                    e.line(&format!("movq {}, {}", t, q));
                } else {
                    e.line(&format!("pextrq {}, {}, {}", t, q, imm));
                }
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
                } else if imm == 0 {
                    e.line(&format!("movd {}, {}", rn(t, 32), q));
                } else {
                    e.line(&format!("pextrd {}, {}, {}", rn(t, 32), q, imm));
                }
                if t == "rax" {
                    ra.store_dst(e, d, "rax");
                }
            }
            _ => return Err("internal error: v128 reached the register path".to_string()),
        },
        Op::Const(c) if ty.is_float() => {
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
        }
        Op::Copy { src } if ty.is_float() => {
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
        }
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_some() => {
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
        }
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_some() => {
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
        }
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_none() => {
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
        }
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_none() => {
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
        }
        Op::Const(c) => {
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
        }
        Op::Bin(op, x, y) => {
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
        }
        // ROUND 72 -- checked "+ - *" (SPEC section 13, item L9). Loaded
        // fresh into rax/rcx here (unlike the preloader path above, which
        // this instruction never takes -- the caller's overflow test needs
        // BOTH operands sitting in known registers, so nothing about this
        // one may be folded into an address computation).
        Op::CheckedBin { op, a, b, msg } => {
            let d = i.dst.ok_or("internal error: checked binary operation without target")?;
            // ROUND 90, stage 2d -- the DIRECT form. See `checked_direct`.
            if checked_direct(e, ra, *op, ty, *a, *b, d, msg, site) {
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
        }
        Op::CheckedDiv { op, a, b, msg_zero, msg_range } => {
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
        }
        Op::CheckedCast { src, from, msg } => {
            let d = i.dst.ok_or("internal error: checked cast without target")?;
            ra.load_ext(e, "rax", *src, *from, 64);
            crate::panic_rt::emit_checked_cast(e, *from, ty, msg, site, &|e: &mut Emitter| {
                ra.load_ext(e, "rdx", *src, *from, 64);
            });
            ra.store_dst(e, d, "rax");
        }
        // ROUND 89 -- the checked ARRAY INDEX (SPEC section 13, item L9).
        // The index is a `usize`, so ONE unsigned comparison against the
        // length decides both ends at once.
        Op::CheckedIdx { idx, len, msg } => {
            let d = i.dst.ok_or("internal error: checked index without target")?;
            if checked_idx_direct(e, ra, *idx, IdxLen::Const(*len), d, msg, site) {
                return Ok(());
            }
            ra.load_ext(e, "rax", *idx, ty, 64);
            crate::panic_rt::emit_checked_idx(e, *len, msg, site);
            ra.store_dst(e, d, "rax");
        }
        Op::CheckedIdxV { idx, len, msg } => {
            let d = i.dst.ok_or("internal error: checked index without target")?;
            if checked_idx_direct(e, ra, *idx, IdxLen::Val(*len), d, msg, site) {
                return Ok(());
            }
            ra.load_ext(e, "rax", *idx, ty, 64);
            ra.load_ext(e, "rcx", *len, FTy::U64, 64);
            crate::panic_rt::emit_checked_idx_v(e, msg, site);
            ra.store_dst(e, d, "rax");
        }
        // ROUND 72 -- explicit "+% -% *%" / "+| -| *|" (SPEC section 13,
        // item L9): never checked, the caller's own well-defined fallback.
        Op::BinWrapSat { kind, op, a, b } => {
            let d = i.dst.ok_or("internal error: wrap/sat binary operation without target")?;
            emit_wrap_sat_ra(e, ra, *kind, *op, ty, *a, *b, d, site)?;
        }
        Op::Cmp { op, ty: oty, a, b } if oty.is_float() => {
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
        }
        Op::Cmp { op, ty: oty, a, b } => {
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
        }
        // ROUND XMM4 -- sign reversal of a floating-point number: the sign is
        // ONE bit. `neg` would read the bit pattern as two's complement, so
        // only bit 31 or 63 is flipped. The mask comes via `rax` into a
        // scratch register (`xmm1`); SSE has no form with a constant.
        Op::Un(UnOp::Neg, x) if ty.is_float() => {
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
        }
        // ROUND RFAST -- the square root: one SSE instruction, computed in
        // `xmm0` like the base path does (`codegen_x86.rs`). Correctly rounded,
        // no partial-register dependency: `xmm0` is fully written by the load.
        Op::Un(UnOp::Sqrt, x) if ty.is_float() => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            let single = ty == FTy::F32;
            // Computed IN the target's own register when it has one (copy in, `sqrtsd w, w`): the
            // result needs no copy out of `xmm0`, and `w, w` keeps the register fully written first.
            let w = ra.fp_work(d);
            ra.fp_into(e, w, *x, single);
            e.line(&format!("{} {}, {}", if single { "sqrtss" } else { "sqrtsd" }, w, w));
            ra.fp_out(e, d, w, single);
        }
        // ROUND RFAST -- `__bits` / `__f64_from_bits` / `__f32_from_bits`: the
        // bit pattern changes the register class, nothing else. The target
        // type is the instruction type, the source keeps its own (same width).
        Op::Un(UnOp::Bits, x) => {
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
        }
        Op::Un(UnOp::Bswap, x) => {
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
        }
        Op::Un(op, x) => {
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
        }
        Op::Cast { src, from } if ty.is_float() || from.is_float() => {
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
        }
        Op::Cast { src, from } => {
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
        }
        Op::GcAddr { regs } => {
            let d = i.dst.ok_or("internal error: gc_state without target")?;
            crate::codegen_x86::emit_gc_addr(e, *regs);
            ra.store_dst(e, d, "rax");
        }
        Op::Alloca { .. } => {
            let d = i.dst.ok_or("internal error: alloca without target")?;
            if ra.a.cell(d).is_some() || ra.a.frame_addr.contains_key(&d) {
                return Ok(()); // promoted or directly addressed cell
            }
            let off = ra
                .a
                .frame
                .alloca_off
                .get(d as usize)
                .copied()
                .flatten()
                .ok_or("internal error: alloca without space")?;
            e.line(&format!("lea rax, [rbp-{}]", off));
            ra.store_dst(e, d, "rax");
        }
        Op::Load { addr } => {
            let d = i.dst.ok_or("internal error: load without target")?;
            if ra.a.alias.contains_key(&d) {
                // Cell alias: the value is already in the cell register,
                // the only use reads it directly through loc().
                return Ok(());
            }
            let bits = ty.bits().max(8);
            if let Some((r, _)) = ra.a.cell(*addr) {
                // Cell in the register: pull out only the relevant width,
                // directly into the target register when possible.
                let t = match ra.a.loc(d) {
                    Loc::Reg(dr) => dr,
                    Loc::Slot(_) => "rax",
                };
                match bits {
                    8 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 8))),
                    16 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 16))),
                    32 => e.line(&format!("mov {}, {}", rn(t, 32), rn(r, 32))),
                    _ => {
                        if t != r {
                            e.line(&format!("mov {}, {}", t, r));
                        }
                    }
                }
                if t != "rax" {
                    return Ok(());
                }
            } else {
                let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
                    (Some(addr), _, _) => addr.text(),
                    (None, Some(off), _) => format!("[rbp-{}]", off),
                    (None, None, Loc::Reg(r)) => format!("[{}]", r),
                    (None, None, Loc::Slot(_)) => {
                        ra.load_full(e, "rcx", *addr);
                        "[rcx]".to_string()
                    }
                };
                // Load DIRECTLY into the target register instead of going
                // through rax and copying afterwards. `mov r9, qword ptr [r9]`
                // is correct: the instruction reads the address before it
                // writes the target. That saves one instruction per memory
                // access — in the loop body of matmul those were two of 24.
                let zr = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                match bits {
                    8 => e.line(&format!("movzx {}, byte ptr {}", rn(zr, 32), mem)),
                    16 => e.line(&format!("movzx {}, word ptr {}", rn(zr, 32), mem)),
                    32 => e.line(&format!("mov {}, dword ptr {}", rn(zr, 32), mem)),
                    _ => e.line(&format!("mov {}, qword ptr {}", zr, mem)),
                }
                if zr != "rax" {
                    return Ok(());
                }
            }
            ra.store_dst(e, d, "rax");
        }
        Op::Store { addr, val } => {
            let bits = ty.bits().max(8);
            if let Some((r, _)) = ra.a.cell(*addr) {
                // The full width is always copied; only the lower `bits`
                // bits are read (uniform access width).
                let o = ra.opnd(*val);
                if o != r {
                    e.line(&format!("mov {}, {}", r, o));
                }
            } else {
                let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
                    (Some(addr), _, _) => addr.text(),
                    (None, Some(off), _) => format!("[rbp-{}]", off),
                    (None, None, Loc::Reg(r)) => format!("[{}]", r),
                    (None, None, Loc::Slot(_)) => {
                        ra.load_full(e, "rcx", *addr);
                        "[rcx]".to_string()
                    }
                };
                let o = ra.opnd_w(*val, bits);
                if o.contains('[') {
                    e.line(&format!("mov {}, {}", rn("rax", bits), o));
                    e.line(&format!("mov {} {}, {}", size_word(bits), mem, rn("rax", bits)));
                } else {
                    e.line(&format!("mov {} {}, {}", size_word(bits), mem, o));
                }
            }
        }
        Op::PtrAdd { base, off } => {
            let d = i.dst.ok_or("internal error: ptradd without target")?;
            // RUNDE TEMPO 3: siehe `Op::Bin` -- dieselbe Faltung.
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
            if let Some(src) = ra.preloader.get(&d).copied() {
                if let Loc::Reg(r) = ra.a.loc(d) {
                    ra.load_full(e, r, src);
                    return Ok(());
                }
            }
            if ra.offset.contains_key(&d) {
                // The offset sits in the following memory access; the address
                // itself is read nowhere else and needs no `lea`.
                return Ok(());
            }
            // `lea` reads BOTH operands before it writes the target — so a
            // collision between target and offset register is harmless there.
            // Only the `mov`+`add` way needs the detour through rax; that is
            // why the target is chosen optimistically here and taken back in
            // the two `add` branches alone.
            let dreg = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            let reg_of = |v: Val| match (ra.a.imm(v), ra.a.place(v)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            let off_reg = reg_of(*off);
            let base_reg = reg_of(*base);
            let mut target = dreg;
            if let Some(boff) = ra.a.frame_addr.get(base).copied() {
                // address = rbp - boff + off  -> a single `lea`
                match (ra.a.imm(*off), off_reg) {
                    (Some(k), _) => {
                        let delta = k - boff as i64;
                        if delta >= 0 {
                            e.line(&format!("lea {}, [rbp+{}]", target, delta));
                        } else {
                            e.line(&format!("lea {}, [rbp-{}]", target, -delta));
                        }
                    }
                    (None, Some(r)) => e.line(&format!("lea {}, [rbp+{}-{}]", target, r, boff)),
                    (None, None) => {
                        e.line(&format!("mov rcx, {}", ra.opnd(*off)));
                        e.line(&format!("lea {}, [rbp+rcx-{}]", target, boff));
                    }
                }
            } else if let (Some(x), Some(k)) = (base_reg, ra.a.imm(*off)) {
                lea_sum(e, target, x, k);
            } else if let (Some(x), Some(y)) = (base_reg, off_reg) {
                e.line(&format!("lea {}, [{}+{}]", target, x, y));
            } else if target != "rax" {
                // The base lies in the frame or is a constant: fetch it to
                // rax once, then ONE `lea` into the target.
                ra.load_full(e, "rax", *base);
                match (ra.a.imm(*off), off_reg) {
                    (Some(k), _) => lea_sum(e, target, "rax", k),
                    (None, Some(y)) => e.line(&format!("lea {}, [rax+{}]", target, y)),
                    (None, None) => {
                        e.line(&format!("add rax, {}", ra.opnd(*off)));
                        target = "rax";
                    }
                }
            } else {
                ra.load_full(e, "rax", *base);
                e.line(&format!("add rax, {}", ra.opnd(*off)));
                target = "rax";
            }
            if target == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        Op::Call { name, args } => {
            // Arguments into the argument registers. The allocation does hand
            // `r8` and `r9` out as a home (`TEMP_REGS`), which is why the
            // register to register moves have to happen IN PARALLEL; operands
            // from memory or immediate constants read no register and come
            // afterwards.
            // Arguments from the seventh on lie on the stack at `call`
            // ([rsp], [rsp+8], …). They are put down FIRST: after that the
            // argument registers are free and are not touched any more. As
            // intermediate storage serves `rax` (never the home of a value);
            // the sources are rbp relative or registers and stay untouched by
            // `sub rsp`.
            //
            // ALIGNMENT: at the `call` boundary `rsp` must be 16-fold aligned.
            // After `push rbp` + `sub rsp, <multiple of 16>` it is; the argument
            // area is therefore rounded up to 16 as well — word for word like
            // the base path in codegen_x86.rs.
            // ROUND XMM3: System V has TWO register sequences -- integers in
            // rdi/rsi/rdx/rcx/r8/r9, floating point in xmm0-xmm7, each
            // counted on its own. Before, this path counted only positions, which was
            // right as long as no function with floating point arrived
            // here.
            let (spot, stack_args) = crate::codegen_x86::place_args(ra.f, args);
            let space = align_up(stack_args.len() as u64 * 8, 16);
            if space > 0 {
                e.line(&format!("sub rsp, {}", space));
                for (k, arg) in stack_args.iter().enumerate() {
                    if ra.f.val_ty(*arg).is_float() {
                        let single = ra.f.val_ty(*arg) == FTy::F32;
                        ra.fp_into(e, "xmm0", *arg, single);
                        e.line(&format!(
                            "{} {} ptr [rsp+{}], xmm0",
                            if single { "movsd" } else { "movsd" },
                            "qword",
                            k * 8
                        ));
                    } else {
                        ra.load_full(e, "rax", *arg);
                        e.line(&format!("mov qword ptr [rsp+{}], rax", k * 8));
                    }
                }
            }
            let mut reg_moves: Vec<(String, String)> = Vec::new();
            let mut later: Vec<(&'static str, Val)> = Vec::new();
            // Floating point arguments IN PARALLEL as well: xmm4-xmm7 are
            // argument registers AND homes of the allocation, so a value that
            // lives in xmm5 must be read before the sixth argument is written
            // there (the same trap as in the prologue; round OPT-GENERAL found
            // its twin on the base path, `load_args`). Register sources first,
            // all at once; memory and constant sources read no register.
            let mut fp_moves: Vec<(String, String)> = Vec::new();
            let mut fp_later: Vec<(&'static str, Val)> = Vec::new();
            for (k, arg) in args.iter().enumerate() {
                let r = match spot[k] {
                    Some(r) => r,
                    None => continue,
                };
                if is_xmm(r) {
                    let single = ra.f.val_ty(*arg) == FTy::F32;
                    let o = ra.fpo(*arg, single);
                    if is_xmm(&o) {
                        if o != r {
                            fp_moves.push((r.to_string(), o));
                        }
                    } else {
                        fp_later.push((r, *arg));
                    }
                    continue;
                }
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    reg_moves.push((r.to_string(), o));
                } else {
                    later.push((r, *arg));
                }
            }
            parallel_xmm_moves(e, &fp_moves);
            for (r, arg) in fp_later {
                let single = ra.f.val_ty(arg) == FTy::F32;
                ra.fp_into(e, r, arg, single);
            }
            parallel_reg_moves(e, &reg_moves);
            for (r, arg) in later {
                ra.load_full(e, r, arg);
            }
            let used_regs: Vec<&str> = spot.iter().flatten().copied().filter(|r| !is_xmm(r)).collect();
            e.line(&format!("call {} #{}", label(name), if used_regs.is_empty() { "-".to_string() } else { used_regs.join(",") }));
            if space > 0 {
                e.line(&format!("add rsp, {}", space));
            }
            if let Some(d) = i.dst {
                if ty.is_float() {
                    ra.fp_out(e, d, "xmm0", ty == FTy::F32);
                } else {
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        // Dynamic dispatch (iface.rs, round 46). Word for word like the `call`
        // above, only the target sits in a register instead of in a
        // symbol. The target is loaded LAST, namely into `rax`: `rax` is never
        // the home of a value (see the head of this file) and no argument
        // register — so the load can destroy neither an argument already set
        // nor the target itself.
        Op::CallIndirect { target, args } => {
            // ROUND CALLI-FLOAT: like `Op::Call` above in EVERY respect --
            // floating point arguments in xmm0-xmm7 (counted on their own),
            // the rest on the stack, and a floating point RESULT from xmm0.
            // This arm used to count positions only and always took `rax`
            // as the result: a call through a function value that returned
            // `f64` (fui textbuf `meas`) came back as garbage in the
            // optimised build, and its float arguments went to integer
            // registers. The base path (codegen_x86.rs) was right all along;
            // `--no-opt` hid the bug.
            let (spot, stack_args) = crate::codegen_x86::place_args(ra.f, args);
            let space = align_up(stack_args.len() as u64 * 8, 16);
            if space > 0 {
                e.line(&format!("sub rsp, {}", space));
                for (k, arg) in stack_args.iter().enumerate() {
                    if ra.f.val_ty(*arg).is_float() {
                        let single = ra.f.val_ty(*arg) == FTy::F32;
                        ra.fp_into(e, "xmm0", *arg, single);
                        e.line(&format!("movsd qword ptr [rsp+{}], xmm0", k * 8));
                    } else {
                        ra.load_full(e, "rax", *arg);
                        e.line(&format!("mov qword ptr [rsp+{}], rax", k * 8));
                    }
                }
            }
            let mut reg_moves: Vec<(String, String)> = Vec::new();
            let mut later: Vec<(&'static str, Val)> = Vec::new();
            let mut fp_moves: Vec<(String, String)> = Vec::new();
            let mut fp_later: Vec<(&'static str, Val)> = Vec::new();
            for (k, arg) in args.iter().enumerate() {
                let r = match spot[k] {
                    Some(r) => r,
                    None => continue,
                };
                if is_xmm(r) {
                    let single = ra.f.val_ty(*arg) == FTy::F32;
                    let o = ra.fpo(*arg, single);
                    if is_xmm(&o) {
                        if o != r {
                            fp_moves.push((r.to_string(), o));
                        }
                    } else {
                        fp_later.push((r, *arg));
                    }
                    continue;
                }
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    reg_moves.push((r.to_string(), o));
                } else {
                    later.push((r, *arg));
                }
            }
            parallel_xmm_moves(e, &fp_moves);
            for (r, arg) in fp_later {
                let single = ra.f.val_ty(arg) == FTy::F32;
                ra.fp_into(e, r, arg, single);
            }
            parallel_reg_moves(e, &reg_moves);
            for (r, arg) in later {
                ra.load_full(e, r, arg);
            }
            // the target LAST, into `rax`: never the home of a value and no
            // argument register
            let target_home = ra.opnd(*target);
            if INDIRECT_CALL_HOMES.contains(&target_home.as_str()) {
                e.line(&format!("call {}", target_home));
            } else {
                ra.load_full(e, "rax", *target);
                e.line("call rax");
            }
            if space > 0 {
                e.line(&format!("add rsp, {}", space));
            }
            if let Some(d) = i.dst {
                if ty.is_float() {
                    ra.fp_out(e, d, "xmm0", ty == FTy::F32);
                } else {
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        Op::VtabAddr { table } => {
            let d = i.dst.ok_or("internal error: vtab without target")?;
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::iface::table_label(table)));
            ra.store_dst(e, d, dr);
        }
        // Round 58 (fnval.rs), like `VtabAddr`: `rax` is never the home of a
        // value, so the address may be built there.
        Op::FnRef { name } => {
            let d = i.dst.ok_or("internal error: fnref without target")?;
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::fnval::record_label(name)));
            ra.store_dst(e, d, dr);
        }
        // Round 89 (statics.rs), like `FnRef`: a link time constant address.
        Op::GlobalAddr { name } => {
            let d = i.dst.ok_or("internal error: globaladdr without target")?;
            if ra.offset.contains_key(&d) || ra.skipped.contains(&d) {
                return Ok(()); // the symbol stands in the access
            }
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::statics::label_of(name)));
            ra.store_dst(e, d, dr);
        }
        Op::Syscall { args } => {
            const SYS_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "r10", "r8", "r9"];
            if args.is_empty() {
                return Err("internal error: syscall without number".to_string());
            }
            // ROUND WINDOWS: not an instruction but a call into the seam.
            // Seven System V arguments -- the seventh over the stack -- and
            // the same parallel move problem as an ordinary call, because
            // `r8`/`r9` are homes of the allocation as well.
            if crate::target::windows() {
                e.line("sub rsp, 16");
                if args.len() >= 7 {
                    ra.load_full(e, "rax", args[6]);
                } else {
                    e.line("xor eax, eax");
                }
                e.line("mov qword ptr [rsp], rax");
                let mut wmoves: Vec<(String, String)> = Vec::new();
                let mut wlater: Vec<(usize, Val)> = Vec::new();
                for k in 0..ARG_REGS.len().min(args.len()) {
                    let o = ra.opnd(args[k]);
                    if is_reg64(&o) {
                        wmoves.push((ARG_REGS[k].to_string(), o));
                    } else {
                        wlater.push((k, args[k]));
                    }
                }
                parallel_reg_moves(e, &wmoves);
                for (k, arg) in wlater {
                    ra.load_full(e, ARG_REGS[k], arg);
                }
                // The unused ones LAST: before the moves they could have
                // destroyed a source that still had to travel.
                for k in args.len()..ARG_REGS.len() {
                    e.line(&format!("mov {}, 0", ARG_REGS[k]));
                }
                e.line(&format!("call {}", label(crate::win_seam::SYSCALL_FN)));
                e.line("add rsp, 16");
                if let Some(d) = i.dst {
                    ra.store_dst(e, d, "rax");
                }
                return Ok(());
            }
            // FIRN r64: the Android forms (codegen_x86.rs,
            // `emit_syscall_android`, the same rewrite on the base path).
            if crate::target::android() && emit_syscall_android_ra(e, ra, i, args)? {
                return Ok(());
            }
            // The same class of bug as with the call: `r10`, `r8` and `r9`
            // are at the same time scratch registers of the allocation.
            let mut sys_moves: Vec<(String, String)> = Vec::new();
            let mut sys_later: Vec<(usize, Val)> = Vec::new();
            for (k, arg) in args.iter().skip(1).enumerate() {
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    sys_moves.push((SYS_REGS[k].to_string(), o));
                } else {
                    sys_later.push((k, *arg));
                }
            }
            parallel_reg_moves(e, &sys_moves);
            for (k, arg) in sys_later {
                ra.load_full(e, SYS_REGS[k], arg);
            }
            ra.load_full(e, "rax", args[0]);
            crate::pgo::instrument::emit_exit_hook_call(e);
            e.line("syscall");
            if let Some(d) = i.dst {
                ra.store_dst(e, d, "rax");
            }
        }
        Op::Select { cond, a, b } => {
            // SPEC §9.2: always `cmov`, never a jump.
            let d = i.dst.ok_or("internal error: select without target")?;
            ra.load_full(e, "rdx", *cond);
            ra.load_full(e, "rax", *b);
            ra.load_full(e, "rcx", *a);
            e.line("test dl, dl");
            e.line("cmovnz rax, rcx");
            ra.store_dst(e, d, "rax");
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
        Op::Copy { src } => {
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
        }
        Op::Phi { .. } => {
            return Err("internal error: phi in the code generator (phi.rs did not run)".into())
        }
        Op::Barrier { val } => {
            let d = i.dst.ok_or("internal error: barrier without target")?;
            ra.load_full(e, "rax", *val);
            e.raw("    # barrier: opaque to every optimization pass");
            ra.store_dst(e, d, "rax");
        }
        Op::SecureZero { addr, size } => {
            ra.load_full(e, "rdi", *addr);
            ra.load_full(e, "rcx", *size);
            e.line("xor eax, eax");
            e.line("cld");
            e.line("rep stosb");
        }
        // Round 49 (thread.rs). As with the atomic addition, rax/rcx/rdx are
        // never the home of a value; on top of that `spawn` uses the system
        // call registers and is entered above as call alike, so that no
        // interval in a caller-saved register lives across it.
        Op::AtomicCas { addr, erw, new } => {
            let d = i.dst.ok_or("internal error: atomcas without target")?;
            ra.load_full(e, "rcx", *addr);
            ra.load_full(e, "rdx", *new);
            ra.load_full(e, "rax", *erw);
            crate::thread::cas_sequence(e);
            ra.store_dst(e, d, "rax");
        }
        Op::ThreadSpawn { arg, stack, ctid } => {
            // ROUND WINDOWS: see codegen_x86.rs -- ENOSYS instead of clone(2).
            if crate::target::windows() {
                let d = i.dst.ok_or("internal error: spawn without target")?;
                ra.load_full(e, "rdi", *arg);
                ra.load_full(e, "rsi", *stack);
                ra.load_full(e, "rdx", *ctid);
                crate::thread::spawn_sequence_windows(e);
                ra.store_dst(e, d, "rax");
                return Ok(());
            }
            let d = i.dst.ok_or("internal error: spawn without target")?;
            ra.load_full(e, "rdi", *arg);
            ra.load_full(e, "rsi", *stack);
            ra.load_full(e, "rdx", *ctid);
            crate::thread::spawn_sequence(e);
            ra.store_dst(e, d, "rax");
        }
        Op::ThreadSelf => {
            let d = i.dst.ok_or("internal error: threadself without target")?;
            if crate::target::windows() {
                crate::thread::self_sequence_windows(e);
            } else {
                crate::thread::self_sequence(e);
            }
            ra.store_dst(e, d, "rax");
        }
        Op::AtomicAdd { addr, val } => {
            // Round 47: ONE instruction, with a `lock` prefix. rax and rcx are
            // never the home of a value (neither CALLEE_SAVED nor TEMP_REGS nor
            // ARG_SPARE/DIV_SPARE), which is why this instruction needs no
            // entry in memop_pos/divsel_pos.
            let d = i.dst.ok_or("internal error: atomadd without target")?;
            ra.load_full(e, "rcx", *addr);
            ra.load_full(e, "rax", *val);
            e.line("lock xadd qword ptr [rcx], rax");
            ra.store_dst(e, d, "rax");
        }
        Op::CopyMem { dst, src, size } => {
            ra.load_full(e, "rdi", *dst);
            ra.load_full(e, "rsi", *src);
            crate::memcpy_idiom::emit_copy_mem(e, *size as u64);
        }
        Op::MemCopy { dst, src, n, esz } => {
            ra.load_full(e, "rdi", *dst);
            ra.load_full(e, "rsi", *src);
            ra.load_full(e, "rcx", *n);
            crate::memcpy_idiom::emit_rep(e, *esz);
        }
        // ROUND 52: unreachable — `unsupported_basic` sends every function
        // containing inline assembler or MMIO to the base path. As an error
        // rather than a silent branch, so that a later loosening flies up.
        Op::MmioLoad { addr } => emit_mmio_load(e, ra, i, *addr)?,
        Op::MmioStore { addr, val } => emit_mmio_store(e, ra, ty, *addr, *val),
        Op::Asm { .. } => {
            return Err("internal error: inline assembler in the register-allocating path".to_string())
        }
    }
    Ok(())
}
