// SPDX-License-Identifier: MPL-2.0
//! Live intervals, segment set operations and register hints.

use super::*;

#[derive(Clone, Copy)]
pub(super) struct Iv {
    pub(super) val: Val,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) weight: u64,
    /// Pool registers that are destroyed while this value is alive
    /// (round 90; see `inst_clobbers`). A register may be handed to the
    /// value exactly when its bit is NOT in here.
    pub(super) killed: RegMask,
    /// ROUND 90 — is this a promoted `alloca` cell? Only measured with, not
    /// acted on: see the note at the hand-out below.
    #[allow(dead_code)]
    pub(super) is_cell: bool,
}

/// Carries out the complete allocation.
/// ROUND XMM3 -- WHICH FLOATING-POINT VALUES MAY GO INTO A REGISTER?
///
/// Only those whose creation AND every use stand in the floating-point path of the
/// output. The reason is not distrust of the allocator, but
/// the construction of the generator: in many places there stands `ra.load_full(e,
/// "rax", v)`, and that emits `mov rax, <slot of v>`. If an
/// `xmm` stood there, that would be a silent error. A value that is touched
/// anywhere else therefore stays in its slot -- there it is readable for
/// every path.
///
/// OUTSIDE are thereby expressly: parameters (the prologue writes them
/// into their slots), results of calls, checked conversions,
/// `Select`, `Barrier`, `CopyMem`, vector instructions and everything that serves
/// as a call argument.
pub(super) fn fp_taugt(f: &Func) -> Vec<bool> {
    let nv = f.val_types.len();
    let mut ok: Vec<bool> = (0..nv).map(|v| sse_class(f.val_ty(v as Val))).collect();
    // ROUND TEMPO: a floating-point PARAMETER may now stay in its register.
    // The prologue has long been able to do that (`Loc::Reg` above, a
    // `movaps` copy or nothing at all); it was excluded only because the
    // allocator path emitted no floating point at the beginning of round XMM3. Every
    // other condition stays: whoever is touched outside the floating-point path
    // or survives a call keeps its slot.
    for i in 0..f.params.len().min(nv) {
        if !f.params[i].is_float() {
            ok[i] = false;
        }
    }
    let mut buf: Vec<Val> = Vec::new();
    for b in &f.blocks {
        for inst in &b.insts {
            if let Some(d) = inst.dst {
                let def_ok = matches!(
                    &inst.op,
                    Op::Const(_) | Op::Bin(..) | Op::Cast { .. } | Op::Load { .. } | Op::Copy { .. }
                ) || matches!(&inst.op, Op::Un(UnOp::Neg | UnOp::Sqrt | UnOp::Bits, _))
                    // ROUND TEMPO 4: the vector instructions of this path.
                    || matches!(&inst.op, Op::Simd { kind, .. } if v128_ra_kind(*kind));
                if !def_ok && (d as usize) < nv {
                    ok[d as usize] = false;
                }
            }
            // ROUND TEMPO -- BUG FROM ROUND XMM3 FIXED. Here there stood
            // formerly "Bin, Cmp, Cast, Copy, Store: always good". That was too
            // generous: the calling convention copies an aggregate
            // EIGHT BYTES AT A TIME, and in doing so there stands a `store.u64` with a
            // value whose type is `f64` (a field `{f32,f32}` travels as one
            // eight-byte in xmm0). This instruction goes through the INTEGER PATH,
            // fetches its operand with `mov` -- and if the value in the meantime
            // lived in an xmm, it wrote nonsense into the frame
            // (measured: `tests/1452_f32_abi.fi` gave 6 instead of 0; in the generated code
            // there stood `mov qword ptr [rbp-360], rbp`).
            //
            // What counts is therefore not the kind of instruction, but whether it
            // REALLY stands in the floating-point path -- that is, exactly the condition
            // under which the output below takes its floating-point branch.
            let use_ok = match &inst.op {
                Op::Bin(..) => inst.ty.is_float(),
                // ROUND TEMPO 8: a copy with `v128` likewise stands in the
                // SSE path -- `emit_inst` has a branch of its own for it
                // (`Op::Copy` with `FTy::V128`, `v_into`/`v_out`). Here there stood
                // `is_float()`, and that is WRONG for `v128`: every value
                // that a vector copy reads thereby lost its register.
                // Measured on the two accumulators of the synthesis filter bank:
                // they fell out of the allocator and ran through the frame.
                Op::Copy { .. } => sse_class(inst.ty),
                Op::Un(UnOp::Neg, _) => inst.ty.is_float(),
                // ROUND RFAST: `sqrt` reads a float, `bits` reads a float or an
                // integer -- both through `fp_into` / `load_full` below.
                Op::Un(UnOp::Sqrt | UnOp::Bits, _) => true,
                Op::Cmp { ty, .. } => ty.is_float(),
                Op::Cast { from, .. } => from.is_float() || inst.ty.is_float(),
                // On a store the VALUE is a floating-point number, the address never
                // -- but only if the instruction itself stores a floating-point
                // number.
                Op::Store { .. } => inst.ty.is_float(),
                // ROUND TEMPO 4: `__v128_store` reads its value here, the
                // address is an integer and does not fall under `ok`.
                // TEMPO 15: `GetU32`/`GetU16` read their vector from the
                // xmm register (`movd`/`pextrw`); their result is an
                // integer and gets NO `ok` here.
                Op::Simd { kind, .. } => {
                    v128_ra_kind(*kind)
                        || matches!(kind, crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 | crate::simd::SimdKind::GetU64)
                }
                _ => false,
            };
            if !use_ok {
                buf.clear();
                inst.op.uses(&mut buf);
                for u in buf.iter() {
                    if (*u as usize) < nv {
                        ok[*u as usize] = false;
                    }
                }
            }
        }
    }
    ok
}

/// ROUND TEMPO 13: do two piece lists (each ascending, closed
/// pieces) share a position?
pub(super) fn segs_meet(a: &[(usize, usize)], b: &[(usize, usize)]) -> bool {
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let (a0, a1) = a[i];
        let (b0, b1) = b[j];
        if a0 <= b1 && b0 <= a1 {
            return true;
        }
        if a1 < b1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    false
}

/// Union of two piece lists, again ascending and without overlap.
pub(super) fn seg_union(a: &[(usize, usize)], b: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = a.iter().chain(b.iter()).copied().collect();
    all.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(all.len());
    for (x, y) in all {
        if let Some(l) = out.last_mut() {
            if x <= l.1 {
                if y > l.1 {
                    l.1 = y;
                }
                continue;
            }
        }
        out.push((x, y));
    }
    out
}

/// Total length of a piece list (number of positions).
pub(super) fn seg_len(a: &[(usize, usize)]) -> u64 {
    a.iter().map(|(x, y)| (y - x + 1) as u64).sum()
}

/// The register each value should get if it is free: the argument register it is passed in, or for
/// a parameter that is not passed on the one it arrives in. Both save the copy between the two.
pub(super) fn argument_hints(f: &Func, pref: &[&'static str]) -> HashMap<Val, usize> {
    let mut hints: HashMap<Val, usize> = HashMap::default();
    if std::env::var_os("FIRN_NO_ARGHINT").is_some() {
        return hints;
    }
    let mut conflicted: Vec<Val> = Vec::new();
    for i in f.blocks.iter().flat_map(|b| b.insts.iter()) {
        if let Op::Call { args, .. } | Op::CallIndirect { args, .. } = &i.op {
            for (arg, idx) in register_places(f, args, pref) {
                if *hints.entry(arg).or_insert(idx) != idx {
                    conflicted.push(arg);
                }
            }
        }
    }
    for v in conflicted {
        hints.remove(&v);
    }
    let params: Vec<Val> = (0..f.params.len() as Val).collect();
    for (param, idx) in register_places(f, &params, pref) {
        hints.entry(param).or_insert(idx);
    }
    hints
}

/// The integer arguments that travel in a register of `pref`, with its index there.
fn register_places(f: &Func, args: &[Val], pref: &[&'static str]) -> Vec<(Val, usize)> {
    let (spot, _) = crate::codegen_x86::place_args(f, args);
    let index = |r: &'static str| pref.iter().position(|p| *p == r);
    args.iter().zip(spot).filter_map(|(arg, r)| Some((*arg, index(r?)?))).collect()
}
