// SPDX-License-Identifier: MPL-2.0
//! `V256` instructions as text, for both code paths of x86-64. Where a value lives is the business
//! of the path (`Places`), what is done with it is written down here once.

use super::AVX2_CELL;
use crate::codegen_x86::Emitter;
use crate::fir::{FTy, Func, Inst, Op, Val};
use crate::simd::SimdKind as K;

/// Where a code path keeps its values.
pub(crate) trait Places {
    /// The vector in a `ymm` register, loaded into `scratch` when it lives in the frame.
    fn vector(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String;
    /// The vector as a register or memory operand.
    fn operand(&self, v: Val) -> String;
    /// The `ymm` register to compute `d` in.
    fn target(&self, d: Val) -> String;
    /// Brings `d` home from the register `target` named or, for a copy, from any other.
    fn finish(&self, e: &mut Emitter, d: Val, from: &str);
    /// The `V128` value in an `xmm` register.
    fn half(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String;
    /// Stores the `xmm` half of `from` as the `V128` value `d`.
    fn finish_half(&self, e: &mut Emitter, d: Val, from: &str);
    fn load_scalar(&self, e: &mut Emitter, to: &str, v: Val);
    fn store_scalar(&self, e: &mut Emitter, d: Val, from: &str);
    /// `[...]` of a pointer value.
    fn address(&self, e: &mut Emitter, v: Val) -> String;
}

/// Does this instruction read or write a `V256`, or belong to the frame of a wide loop?
pub(crate) fn is_wide(f: &Func, i: &Inst) -> bool {
    if i.ty == FTy::V256 {
        return true;
    }
    match &i.op {
        Op::Simd { kind: K::HasAvx2 | K::ZeroUpper | K::StoreWide | K::Half, .. } => true,
        Op::Simd { kind: K::MoveMaskF32 | K::MoveMaskF64, args, .. } => f.val_ty(args[0]) == FTy::V256,
        _ => false,
    }
}

/// `m d, a, b`: the instructions that work lane by lane.
pub(crate) fn lane_instruction(kind: K) -> Option<&'static str> {
    Some(match kind {
        K::Add8 => "vpaddb",
        K::Add32 => "vpaddd",
        K::Add64 => "vpaddq",
        K::Sub32 => "vpsubd",
        K::Sub64 => "vpsubq",
        K::And => "vpand",
        K::AndNot => "vpandn",
        K::Or => "vpor",
        K::Xor => "vpxor",
        K::AddF32 => "vaddps",
        K::SubF32 => "vsubps",
        K::MulF32 => "vmulps",
        K::DivF32 => "vdivps",
        K::AddF64 => "vaddpd",
        K::SubF64 => "vsubpd",
        K::MulF64 => "vmulpd",
        K::DivF64 => "vdivpd",
        _ => return None,
    })
}

fn shift_instruction(kind: K) -> Option<&'static str> {
    Some(match kind {
        K::Shl32 => "vpslld",
        K::Shr32 => "vpsrld",
        K::Shl64 => "vpsllq",
        K::Shr64 => "vpsrlq",
        _ => return None,
    })
}

/// `ymm5` -> `xmm5`
fn half_name(ymm: &str) -> String {
    ymm.replacen('y', "x", 1)
}

pub(crate) fn emit(e: &mut Emitter, at: &dyn Places, i: &Inst) -> Result<(), String> {
    let missing = "internal error: wide instruction without target";
    match &i.op {
        Op::Copy { src } => {
            let d = i.dst.ok_or(missing)?;
            let from = at.vector(e, *src, "ymm0");
            let to = at.target(d);
            if to == "ymm0" {
                at.finish(e, d, &from);
            } else if to != from {
                e.line(&format!("vmovdqu {to}, {from}"));
            }
            Ok(())
        }
        Op::Simd { kind: K::StoreWide, args, .. } => {
            let from = at.vector(e, args[1], "ymm0");
            let mem = at.address(e, args[0]);
            e.line(&format!("vmovdqu ymmword ptr {mem}, {from}"));
            Ok(())
        }
        Op::Simd { kind: K::ZeroUpper, .. } => {
            e.line("vzeroupper");
            Ok(())
        }
        Op::Simd { kind, args, imm } => emit_value(e, at, i.dst.ok_or(missing)?, *kind, args, *imm),
        _ => Err("internal error: not a wide instruction".to_string()),
    }
}

fn emit_value(e: &mut Emitter, at: &dyn Places, d: Val, kind: K, args: &[Val], imm: u8) -> Result<(), String> {
    match kind {
        K::HasAvx2 => {
            e.line(&format!("movzx eax, byte ptr [rip + {AVX2_CELL}]"));
            at.store_scalar(e, d, "rax");
            return Ok(());
        }
        K::MoveMaskF32 | K::MoveMaskF64 => {
            let m = if kind == K::MoveMaskF32 { "vmovmskps" } else { "vmovmskpd" };
            let from = at.vector(e, args[0], "ymm0");
            e.line(&format!("{m} eax, {from}"));
            at.store_scalar(e, d, "rax");
            return Ok(());
        }
        K::Half => {
            let from = at.vector(e, args[0], "ymm0");
            e.line(&format!("vextracti128 xmm0, {from}, {imm}"));
            at.finish_half(e, d, "xmm0");
            return Ok(());
        }
        _ => {}
    }
    let to = at.target(d);
    emit_vector_value(e, at, &to, kind, args, imm)?;
    at.finish(e, d, &to);
    Ok(())
}

fn emit_vector_value(e: &mut Emitter, at: &dyn Places, to: &str, kind: K, args: &[Val], imm: u8) -> Result<(), String> {
    if let Some(m) = lane_instruction(kind) {
        let a = at.vector(e, args[0], "ymm0");
        let b = at.operand(args[1]);
        e.line(&format!("{m} {to}, {a}, {b}"));
        return Ok(());
    }
    if let Some(m) = shift_instruction(kind) {
        let a = at.vector(e, args[0], "ymm0");
        e.line(&format!("{m} {to}, {a}, {imm}"));
        return Ok(());
    }
    match kind {
        K::Join => {
            let low = at.half(e, args[0], "xmm0");
            let high = at.half(e, args[1], "xmm1");
            e.line(&format!("vinserti128 {to}, {}, {high}, 1", low.replacen('x', "y", 1)));
        }
        K::LoadWide => {
            let mem = at.address(e, args[0]);
            e.line(&format!("vmovdqu {to}, ymmword ptr {mem}"));
        }
        K::Zero => e.line(&format!("vpxor {to}, {to}, {to}")),
        // Both write the whole register, the lanes above the lowest become zero.
        K::LowU64 => {
            at.load_scalar(e, "rax", args[0]);
            e.line(&format!("vmovq {}, rax", half_name(to)));
        }
        K::FromU64 if args[0] == args[1] => {
            at.load_scalar(e, "rax", args[0]);
            e.line(&format!("vmovq {}, rax", half_name(to)));
            e.line(&format!("vpbroadcastq {to}, {}", half_name(to)));
        }
        _ => return Err(format!("internal error: {kind:?} has no wide form")),
    }
    Ok(())
}
