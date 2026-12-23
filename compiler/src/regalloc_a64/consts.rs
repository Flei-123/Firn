// SPDX-License-Identifier: GPL-2.0-only
//! Constants one instruction can build. They never need a slot: each use either has an immediate form, or rebuilds the
//! constant, or reads the register the constant got because it is wanted inside a loop.

use super::integral;
use crate::a64fold::{Folds, Operand};
use crate::fir::{BinOp, FTy, Func, Inst, Op, Val};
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
pub(super) fn buildable(f: &Func, folds: &Folds, defs: &[u32]) -> HashMap<Val, i64> {
    let mut out = HashMap::default();
    let mut long = HashMap::default();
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
        } else if integral(i.ty) {
            long.insert(d, bits);
        }
    }
    keep_immediates(f, folds, &mut long);
    out.extend(long);
    out
}

/// Leaves the constants all of whose uses have an immediate form: how long it takes to build them never matters.
fn keep_immediates(f: &Func, folds: &Folds, long: &mut HashMap<Val, i64>) {
    let mut buf = Vec::new();
    for b in &f.blocks {
        if let Some(v) = crate::usecount::terminator_use(&b.term) {
            long.remove(&v);
        }
        for i in &b.insts {
            if long.is_empty() {
                return;
            }
            buf.clear();
            i.op.uses(&mut buf);
            let with_forms = matches!(i.op, Op::Bin(..) | Op::Cmp { .. } | Op::PtrAdd { .. });
            for v in &buf {
                if long.get(v).map_or(false, |&c| !with_forms || wants_register(i, *v, c, folds)) {
                    long.remove(v);
                }
            }
        }
    }
}

/// `add`/`sub` take twelve bits, optionally shifted by twelve; a negative number swaps the two.
pub(crate) fn arith_imm(c: i64) -> bool {
    let u = c.unsigned_abs();
    u <= 0xfff || (u & 0xfff == 0 && u <= 0xfff_000)
}

/// The constant as the signed number of the width `add`/`sub` compute in: `x + 0xffffffff` is `x - 1` in 32 bits.
fn at_width(c: i64, ty: FTy) -> i64 {
    if ty.bits() > 32 { c } else { c as i32 as i64 }
}

/// Would this use of the constant `v` cost an instruction if `v` had no register?
pub(super) fn wants_register(i: &Inst, v: Val, c: i64, folds: &Folds) -> bool {
    if let Op::Bin(_, a, b) = &i.op {
        if let Some((_, operand)) = folds.operand_of(*a, *b) {
            // With a small operation inside there is no room for a number, except for the mask of a bit field.
            return !matches!(operand, Operand::Field { .. });
        }
    }
    match &i.op {
        Op::Bin(op, a, b) if i.ty.is_float() => !(*op == BinOp::Mul && doubling(c, i.ty)) || a == b,
        Op::Bin(op, a, b) => match op {
            BinOp::Add => !arith_imm(at_width(c, i.ty)),
            BinOp::Sub => *a == v || !arith_imm(at_width(c, i.ty)),
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let wide = i.ty.bits() > 32;
                let pattern = if wide { c as u64 } else { c as u32 as u64 };
                crate::a64enc::logical_imm(pattern, wide).is_none()
            },
            BinOp::Mul => !(c > 1 && (c as u64).is_power_of_two()),
            BinOp::Div | BinOp::Rem => true,
            _ => *a == v && a != b,
        },
        Op::Cmp { ty, .. } if ty.is_float() => c != 0,
        Op::Cmp { a, .. } => *a == v || !arith_imm(c),
        Op::PtrAdd { .. } => !arith_imm(c),
        Op::Store { .. } | Op::Select { .. } => c != 0,
        _ => false,
    }
}

/// `x * 2.0` is `x + x`, bit for bit.
pub(crate) fn doubling(c: i64, ty: FTy) -> bool {
    c as u64 == if ty == FTy::F32 { 2f32.to_bits() as u64 } else { 2f64.to_bits() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uses(op: Op, ty: FTy, c: i64) -> bool {
        wants_register(&Inst::new(Some(2), ty, op), 1, c, &Folds::default())
    }

    #[test]
    fn a_use_with_an_immediate_form_wants_no_register() {
        assert!(!uses(Op::Bin(BinOp::Add, 0, 1), FTy::U64, 4095));
        assert!(!uses(Op::Bin(BinOp::Add, 0, 1), FTy::U64, -8));
        assert!(uses(Op::Bin(BinOp::Add, 0, 1), FTy::U64, 4097));
        assert!(uses(Op::Bin(BinOp::Sub, 1, 0), FTy::U64, 7));
        assert!(!uses(Op::Store { addr: 0, val: 1 }, FTy::U64, 0));
        assert!(uses(Op::Store { addr: 0, val: 1 }, FTy::U64, 32));
    }

    #[test]
    fn a_float_constant_wants_one_unless_it_doubles() {
        assert!(uses(Op::Bin(BinOp::Add, 0, 1), FTy::F64, 2f64.to_bits() as i64));
        assert!(!uses(Op::Bin(BinOp::Mul, 0, 1), FTy::F64, 2f64.to_bits() as i64));
        assert!(uses(Op::Bin(BinOp::Mul, 0, 1), FTy::F64, 3f64.to_bits() as i64));
    }
}
