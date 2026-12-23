// SPDX-License-Identifier: GPL-2.0-only
//! Constants that are rebuilt at every use instead of occupying a register or a slot.

use super::integral;
use crate::fir::{FTy, Func, Op, Val};
use crate::fx::HashMap;

/// Does `codegen_a64::imm_into` write this value in exactly one instruction (`mov r, xzr`, `movz` or `movn`)?
/// Then rebuilding it is never worse than reading it out of a slot.
pub(crate) fn cheap_const(v: i64) -> bool {
    let u = v as u64;
    let chunks = [u & 0xffff, (u >> 16) & 0xffff, (u >> 32) & 0xffff, (u >> 48) & 0xffff];
    let nonzero = chunks.iter().filter(|x| **x != 0).count();
    let not_ones = chunks.iter().filter(|x| **x != 0xffff).count();
    nonzero <= 1 || not_ones <= 1
}

/// The immediate operand text of `fmov d, #imm8` (`None` if the bit pattern is not one of the 256 values of
/// the form), `"0"` for +0.0 (built from the zero register instead).
pub(crate) fn fp_imm_text(bits: u64, single: bool) -> Option<String> {
    if bits == 0 {
        return Some("0".to_string());
    }
    if single {
        let b = bits as u32;
        let e = (b >> 25) & 0x1f;
        if b & 0x7ffff != 0 || !(e == 0 || e == 0x1f) || ((b >> 30) & 1) == (e & 1) {
            return None;
        }
        Some(format!("{:?}", f32::from_bits(b)))
    } else {
        let e = (bits >> 54) & 0xff;
        if bits & 0xffff_ffff_ffff != 0 || !(e == 0 || e == 0xff) || ((bits >> 62) & 1) == (e & 1) {
            return None;
        }
        Some(format!("{:?}", f64::from_bits(bits)))
    }
}

/// Only a value with exactly one definition IS the constant its `const` instruction names: after phi
/// elimination a value can be written from several blocks.
pub(super) fn rebuilt(f: &Func, defs: &[u32]) -> HashMap<Val, i64> {
    let mut out = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        let (Some(d), Op::Const(c)) = (i.dst, &i.op) else { continue };
        if defs.get(d as usize) != Some(&1) || f.is_secret(d) {
            continue;
        }
        let bits = i.ty.truncate(*c) as i64;
        let cheap = match i.ty {
            FTy::F32 | FTy::F64 => fp_imm_text(bits as u64, i.ty == FTy::F32).is_some(),
            t => integral(t) && cheap_const(bits),
        };
        if cheap {
            out.insert(d, bits);
        }
    }
    out
}
