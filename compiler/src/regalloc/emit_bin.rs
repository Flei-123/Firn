// SPDX-License-Identifier: MPL-2.0
//! Binary operations, LEA forms and memory-operand folding.

use super::*;

/// `lea target, [base + offset]` — the address computation of the processor
/// as an arithmetic unit. The gain is no cosmetics: `mov d, a` + `add d, b`
/// are two instructions and destroy `d`, `lea d, [a+b]` is one and only reads.
/// That way half the register shuffling in address computations
/// (`base + i*width`) disappears — in `bench/firn/matmul.fi` 14 of the 27
/// instructions of the inner loop were pure register copies.
///
/// **64 bits only.** For 32-bit targets `add eax, ecx` zeroes the upper 32
/// bits, `lea rax, [rcx+rdx]` does not — the difference becomes visible as
/// soon as the value is passed on as a 64-bit value. That is why the narrow
/// case stays with the old way.
///
/// **Flags.** `lea` sets none, `add` does. That is harmless here: in FIR
/// every comparison is an `Op::Cmp` of its own that produces its
/// `cmp`/`setcc` immediately one after the other. No `setcc`, `jcc` or
/// `cmov` ever reads the flags of a FIR arithmetic operation.
/// Does exactly one operand lie in a register and the other in the frame
/// (no immediate)? Then the way through rax with a closing `lea` pays off.
pub(super) fn add_over_rax(ra: &Ra, a: Val, b: Val) -> bool {
    let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
    let is_frame = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Slot(_));
    (is_reg(a) && is_frame(b)) || (is_frame(a) && is_reg(b))
}

/// Can `d = a op b` be written as a single `lea`?
///
/// Only with a target register, and only when the operands really do qualify
/// as address parts: register + register, register + immediate, immediate +
/// register. For `sub` additionally `k != i64::MIN`, because `-k` would
/// overflow otherwise.
///
/// **ROUND TEMPO 11 — ALSO WITH A 32-BIT RESULT.** Here there stood
/// `ty.bits() <= 32 -> no`, and that cost two million instructions in the
/// MP3 decoder: every `i + 1` on an `i32` became `mov rdx,r10` +
/// `add edx,1` instead of `lea edx,[r10+1]`.
///
/// It is allowed, and the reason is a calculation, not an opinion: `lea r32,
/// m` forms the address in full 64 bits and stores the lower 32 of it
/// (the rest of the register becomes zero, exactly as with any write to a
/// 32-bit register). Addition is compatible with taking the residue class --
/// the lower 32 bits of `(x + y)` depend only on the lower 32 bits of
/// `x` and `y`. So `lea r32,[x64+y64]` is, down to the bit, the same as
/// `add r32, y32`. For the narrower types the same holds: the path here
/// calculates them in 32 bits anyway (`bits = if wide {64} else {32}`).
///
/// The displacement in the `lea` is a SIGNED 32-bit field. An
/// immediate value may, however, exhaust the whole unsigned range at 32 bits
/// (`immediate_consts`), so it is reinterpreted when written
/// -- `0xFFFFFFFF` becomes `-1`, and that is the same number modulo 2^32.
pub(super) fn lea_possible(ra: &Ra, op: BinOp, ty: FTy, a: Val, b: Val, d: Val) -> bool {
    if ty.is_float() || ty == FTy::V128 || !matches!(ra.a.loc(d), Loc::Reg(_)) {
        return false;
    }
    let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
    match op {
        BinOp::Add => {
            (is_reg(a) && is_reg(b))
                || (is_reg(a) && ra.a.imm(b).is_some())
                || (ra.a.imm(a).is_some() && is_reg(b))
        }
        BinOp::Sub => is_reg(a) && matches!(ra.a.imm(b), Some(k) if k != i64::MIN),
        _ => false,
    }
}

pub(super) fn lea_sum(e: &mut Emitter, target: &str, base: &str, offset: i64) {
    if offset >= 0 {
        e.line(&format!("lea {}, [{}+{}]", target, base, offset));
    } else {
        e.line(&format!("lea {}, [{}-{}]", target, base, -(offset as i128) as i64));
    }
}

pub(super) fn emit_bin(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
) -> Result<(), String> {
    emit_bin_mem(e, ra, op, ty, a, b, d, None)
}

/// `emit_bin` with an optional MEMORY operand for `b` (floating point only): the load of `b` was
/// folded into the arithmetic instruction (`mulsd xmm, qword ptr [mem]`), see `fold_float_load`.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_bin_mem(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    mem_b: Option<String>,
) -> Result<(), String> {
    // ROUND XMM3 -- the four basic arithmetic operations on the SSE unit. The calculation
    // is done IN the destination register if the value has one; otherwise in `xmm0`. If
    // the second operand happens to lie in the destination register, it is saved beforehand to
    // `xmm1` -- otherwise the copy of the first would overwrite it.
    if ty.is_float() {
        let single = ty == FTy::F32;
        let m = match (op, single) {
            (BinOp::Add, true) => "addss",
            (BinOp::Sub, true) => "subss",
            (BinOp::Mul, true) => "mulss",
            (BinOp::Div, true) => "divss",
            (BinOp::Add, false) => "addsd",
            (BinOp::Sub, false) => "subsd",
            (BinOp::Mul, false) => "mulsd",
            (BinOp::Div, false) => "divsd",
            _ => {
                return Err(format!(
                    "internal error: operator '{:?}' is not defined for {}",
                    op,
                    ty.name()
                ))
            }
        };
        let w = ra.fp_work(d);
        // ROUND TEMPO 2 -- THE THREE-OPERAND FORM. `vmulss d, a, b` names its
        // destination itself; with that the copy that SSE forces drops out (in the
        // hot loop of the synthesis filter bank there stood 50 such
        // `movaps`). The first source MUST be a register, the second may be
        // memory.
        if crate::target::avx() && std::env::var_os("FIRN_NO_VEX3").is_none() {
            let oa = ra.fpo(a, single);
            let src1 = if is_xmm(&oa) {
                oa
            } else {
                ra.fp_into(e, "xmm0", a, single);
                "xmm0".to_string()
            };
            let src2 = match &mem_b {
                Some(mm) => mm.clone(),
                None => ra.fpo(b, single),
            };
            e.line(&format!("v{} {}, {}, {}", m, w, src1, src2));
            ra.fp_out(e, d, w, single);
            return Ok(());
        }
        // ROUND TEMPO -- SWAP INSTEAD OF COPY. `addss`/`mulss` have only
        // the two-operand form: the calculation is done into the destination register, so
        // the first operand must go in beforehand. If the SECOND operand already lies
        // there, that used to cost two instructions (saving to `xmm1`, then the
        // copy of the first). Addition and multiplication are commutative --
        // also in floating point, bit for bit, because both operations
        // round symmetrically (for NaN the same holds: the result is a
        // quiet NaN, and Firn promises no particular payload pattern).
        // Subtraction and division stay untouched.
        let (a, b) = if mem_b.is_none() && matches!(op, BinOp::Add | BinOp::Mul) {
            let wb = matches!(ra.a.place(b), Loc::Reg(r) if r == w);
            let wa = matches!(ra.a.place(a), Loc::Reg(r) if r == w);
            if wb && !wa {
                (b, a)
            } else {
                (a, b)
            }
        } else {
            (a, b)
        };
        let mut ob = match &mem_b {
            Some(mm) => mm.clone(),
            None => ra.fpo(b, single),
        };
        if is_xmm(&ob) && ob == w {
            e.line(&format!("movaps xmm1, {}", ob));
            ob = "xmm1".to_string();
        }
        ra.fp_into(e, w, a, single);
        e.line(&format!("{} {}, {}", m, w, ob));
        ra.fp_out(e, d, w, single);
        return Ok(());
    }
    let wide = ty.bits() > 32;
    let bits = if wide { 64 } else { 32 };
    match op {
        BinOp::Mul if ra.a.imm(b).is_some() => {
            // `imul` has no two operand form with an immediate; powers of two
            // turn into a shift.
            let k = ra.a.imm(b).unwrap_or(1);
            let dst_reg = match (ra.a.loc(d), ra.a.loc(a)) {
                (Loc::Reg(r), _) => r,
                (Loc::Slot(_), _) => "rax",
            };
            // ROUND SPEED -- `lea` instead of `mov` + `shl`.
            //
            // Scaling an index is the most frequent multiplication there
            // is, and `lea` does it in ONE instruction with a free target:
            // `[x*4]` for four, `[x+x*2]` for three, `[x+x*4]` for five,
            // `[x+x*8]` for nine. It needs the source in a register (an
            // immediate has been folded long before) and 64 bit operands --
            // a 32 bit `lea` would have to be written `[eax*4]`, which
            // assembles but computes with a 32 bit address size, and that
            // is a different question from a 32 bit result.
            //
            // Where it bites: `bench/firn/matmul.fi` at `release-safe`. The
            // checked pointer addition blocks the address folding, so the
            // `* 4` of every index really is emitted, twice per iteration
            // of the innermost loop, as `mov rdx, rsi` + `shl rdx, 2`.
            let src_reg = match (ra.a.imm(a), ra.a.place(a)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            if wide {
                if let Some(x) = src_reg {
                    let form = match k {
                        2 => Some(format!("[{}+{}]", x, x)),
                        3 => Some(format!("[{}+{}*2]", x, x)),
                        4 => Some(format!("[{}*4]", x)),
                        5 => Some(format!("[{}+{}*4]", x, x)),
                        8 => Some(format!("[{}*8]", x)),
                        9 => Some(format!("[{}+{}*8]", x, x)),
                        _ => None,
                    };
                    if let Some(f) = form {
                        e.line(&format!("lea {}, {}", dst_reg, f));
                        if dst_reg == "rax" {
                            ra.store_dst(e, d, "rax");
                        }
                        return Ok(());
                    }
                }
            }
            let shift = if k > 1 && (k & (k - 1)) == 0 { Some(k.trailing_zeros()) } else { None };
            match shift {
                Some(sh) => {
                    ra.load_full(e, dst_reg, a);
                    e.line(&format!("shl {}, {}", rn(dst_reg, bits), sh));
                }
                None => {
                    e.line(&format!("imul {}, {}, {}", rn(dst_reg, bits), ra.opnd_w(a, bits), k))
                }
            }
            if dst_reg == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        // `lea` instead of `mov`+`add`: one instruction, no destroyed target,
        // and it works even when the second operand already lies in the target
        // register — there the old way fell back to the rax detour with THREE
        // instructions.
        //
        // The condition checks the lea case COMPLETELY. There is deliberately no
        // fallback path here: everything else falls into the branch below,
        // which brings its own protection along (if the second operand sits in
        // the target register, the computation has to go through rax). A
        // fallback path without that protection produced
        // `mov r9, [rbp-8]` + `add r9, r9` on the first attempt — matmul ran
        // into a memory access fault. That bug is the reason for this form.
        BinOp::Add | BinOp::Sub if lea_possible(ra, op, ty, a, b, d) => {
            let dr0 = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("lea_possible requires a target register"),
            };
            // ROUND TEMPO 11: the DESTINATION in the width of the calculation, the
            // address parts always in 64 bits -- `lea eax,[rbx+1]` is the
            // right form, `lea eax,[ebx+1]` would be an address calculation with
            // 32-bit address size and thereby a different question.
            let dr = rn(dr0, bits);
            let dr = dr.as_str();
            let reg_of = |v: Val| match (ra.a.imm(v), ra.a.place(v)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            // The displacement is a signed 32-bit field.
            let disp = |k: i64| -> i64 {
                if bits == 64 {
                    k
                } else {
                    k as u32 as i32 as i64
                }
            };
            match op {
                BinOp::Add => match (reg_of(a), reg_of(b), ra.a.imm(a), ra.a.imm(b)) {
                    (Some(x), Some(y), _, _) => e.line(&format!("lea {}, [{}+{}]", dr, x, y)),
                    (Some(x), None, _, Some(k)) => lea_sum(e, dr, x, disp(k)),
                    (None, Some(y), Some(k), _) => lea_sum(e, dr, y, disp(k)),
                    _ => unreachable!("lea_possible has guaranteed the case"),
                },
                _ => match (reg_of(a), ra.a.imm(b)) {
                    (Some(x), Some(k)) => lea_sum(e, dr, x, -disp(k)),
                    _ => unreachable!("lea_possible has guaranteed the case"),
                },
            }
        }
        // One operand lies in the frame, the other in a register — by far the
        // most frequent case in address computations (`base + offset`, where
        // the base is a parameter in the frame). Fetch it to rax once, then
        // ONE `lea` into the target. The general branch below needs three
        // instructions here, because the target coincides with the register
        // operand and it therefore has to compute through rax and copy back.
        BinOp::Add if wide && matches!(ra.a.loc(d), Loc::Reg(_)) && add_over_rax(ra, a, b) => {
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("excluded by the condition"),
            };
            let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
            // `+` is commutative: the register operand becomes the index part.
            let (out_frame, in_reg) = if is_reg(b) { (a, b) } else { (b, a) };
            let y = match ra.a.place(in_reg) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("add_via_rax has reserved a register"),
            };
            ra.load_full(e, "rax", out_frame);
            e.line(&format!("lea {}, [rax+{}]", dr, y));
        }
        BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Mul => {
            let m = match op {
                BinOp::Add => "add",
                BinOp::Sub => "sub",
                BinOp::And => "and",
                BinOp::Or => "or",
                BinOp::Xor => "xor",
                _ => "imul",
            };
            // compute directly in the target register when possible
            if let Loc::Reg(dr) = ra.a.loc(d) {
                let ob = ra.opnd_w(b, bits);
                if ob != rn(dr, bits) {
                    ra.load_full(e, dr, a);
                    e.line(&format!("{} {}, {}", m, rn(dr, bits), ob));
                    return Ok(());
                }
                // ROUND WINA: the second operand already is the target and the
                // operator is commutative -- swap instead of the detour
                // through `rax`: `xor dst, a`.
                if int_commutative_bin(op) && ra.a.imm(a).is_none() {
                    let oa = ra.opnd_w(a, bits);
                    e.line(&format!("{} {}, {}", m, rn(dr, bits), oa));
                    return Ok(());
                }
            }
            ra.load_full(e, "rax", a);
            e.line(&format!("{} {}, {}", m, rn("rax", bits), ra.opnd_w(b, bits)));
            ra.store_dst(e, d, "rax");
        }
        BinOp::Div | BinOp::Rem => {
            // ROUND SPEED -- dividing by a CONSTANT without `div`.
            if let Some(k) = ra.a.imm(b) {
                if emit_div_const(e, ra, op, ty, a, k, d) {
                    return Ok(());
                }
            }
            ra.load_ext(e, "rax", a, ty, bits);
            ra.load_ext(e, "rcx", b, ty, bits);
            if ty.signed() {
                crate::codegen_x86::signed_div_wrap_guard(e, op == BinOp::Div, wide);
                if wide {
                    e.line("cqo");
                    e.line("idiv rcx");
                } else {
                    e.line("cdq");
                    e.line("idiv ecx");
                }
            } else {
                e.line("xor edx, edx");
                if wide {
                    e.line("div rcx");
                } else {
                    e.line("div ecx");
                }
            }
            let res = if op == BinOp::Div { "rax" } else { "rdx" };
            ra.store_dst(e, d, res);
        }
        BinOp::Rotr32 => {
            // `rotate.rs`: rotate the low 32 bits right by the constant `b` (1..=31); `ror r32`
            // zero-extends into the full register, exactly the FIR semantics.
            let k = match ra.a.imm(b) {
                Some(k) if (1..=31).contains(&k) => k,
                _ => return Err("internal error: rotr32 needs a constant distance in 1..=31".to_string()),
            };
            match ra.a.loc(d) {
                Loc::Reg(dr) => {
                    ra.load_ext(e, dr, a, FTy::U32, 32);
                    e.line(&format!("ror {}, {}", rn(dr, 32), k));
                }
                Loc::Slot(_) => {
                    ra.load_ext(e, "rax", a, FTy::U32, 32);
                    e.line(&format!("ror eax, {}", k));
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        BinOp::Rotl => {
            if let Some(k) = ra.a.imm(b) {
                let k = k & if bits == 64 { 63 } else { 31 };
                match ra.a.loc(d) {
                    Loc::Reg(dr) => {
                        ra.load_full(e, dr, a);
                        e.line(&format!("rol {}, {}", rn(dr, bits), k));
                    }
                    Loc::Slot(_) => {
                        ra.load_full(e, "rax", a);
                        e.line(&format!("rol {}, {}", rn("rax", bits), k));
                        ra.store_dst(e, d, "rax");
                    }
                }
            } else {
                ra.load_full(e, "rax", a);
                ra.load_full(e, "rcx", b);
                e.line(&format!("rol {}, cl", rn("rax", bits)));
                ra.store_dst(e, d, "rax");
            }
        }
        BinOp::Shl | BinOp::Shr => {
            let m = match (op, ty.signed()) {
                (BinOp::Shl, _) => "shl",
                (_, true) => "sar",
                (_, false) => "shr",
            };
            if let Some(k) = ra.a.imm(b) {
                // constant distance: immediate form, no rcx build-up.
                // Mask like the CPU (32 bits: 5 bits, 64 bits: 6 bits); FIR does
                // not let widths >= the bit width through the optimizer in the
                // first place, but the mask keeps the assembler text within the
                // imm8 frame.
                let k = k & if bits == 64 { 63 } else { 31 };
                // shift directly in the target register when it has one
                match ra.a.loc(d) {
                    Loc::Reg(dr) => {
                        ra.load_ext(e, dr, a, ty, bits);
                        e.line(&format!("{} {}, {}", m, rn(dr, bits), k));
                    }
                    Loc::Slot(_) => {
                        ra.load_ext(e, "rax", a, ty, bits);
                        e.line(&format!("{} {}, {}", m, rn("rax", bits), k));
                        ra.store_dst(e, d, "rax");
                    }
                }
            } else {
                ra.load_ext(e, "rax", a, ty, bits);
                ra.load_full(e, "rcx", b);
                e.line(&format!("{} {}, cl", m, rn("rax", bits)));
                ra.store_dst(e, d, "rax");
            }
        }
    }
    Ok(())
}
