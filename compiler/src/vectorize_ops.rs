// SPDX-License-Identifier: MPL-2.0
//! Which scalar operations have a lane-wise SSE2 form, and which one.

use crate::fir::{BinOp, FTy};
use crate::simd::SimdKind;
use crate::vectorize::elem_bits;

/// One scalar operation, written per lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LaneOp {
    /// `a op b`
    Pair(SimdKind),
    /// `a` shifted by a constant
    Shift(SimdKind, u8),
    /// `(a << k) + a`: SSE2 has no 64-bit multiply.
    ShiftAdd(u8),
}

pub(crate) fn pair_kind(op: BinOp, ty: FTy) -> Option<SimdKind> {
    Some(match (op, ty) {
        (BinOp::Add, FTy::F32) => SimdKind::AddF32,
        (BinOp::Sub, FTy::F32) => SimdKind::SubF32,
        (BinOp::Mul, FTy::F32) => SimdKind::MulF32,
        (BinOp::Div, FTy::F32) => SimdKind::DivF32,
        (BinOp::Add, FTy::F64) => SimdKind::AddF64,
        (BinOp::Sub, FTy::F64) => SimdKind::SubF64,
        (BinOp::Mul, FTy::F64) => SimdKind::MulF64,
        (BinOp::Div, FTy::F64) => SimdKind::DivF64,
        (_, FTy::F32 | FTy::F64) => return None,
        (BinOp::Xor, _) => SimdKind::Xor,
        (BinOp::And, _) => SimdKind::And,
        (BinOp::Or, _) => SimdKind::Or,
        (BinOp::Add, FTy::I64 | FTy::U64) => SimdKind::Add64,
        (BinOp::Sub, FTy::I64 | FTy::U64) => SimdKind::Sub64,
        (BinOp::Add, FTy::I32 | FTy::U32) => SimdKind::Add32,
        (BinOp::Sub, FTy::I32 | FTy::U32) => SimdKind::Sub32,
        (BinOp::Add, FTy::I8 | FTy::U8) => SimdKind::Add8,
        _ => return None,
    })
}

pub(crate) fn shift_add_kinds(ebits: u32) -> (SimdKind, SimdKind) {
    if ebits == 64 {
        (SimdKind::Shl64, SimdKind::Add64)
    } else {
        (SimdKind::Shl32, SimdKind::Add32)
    }
}

/// `konst` is the value of the second operand when it is known.
pub(crate) fn lane_op(op: BinOp, ty: FTy, konst: Option<i128>) -> Option<LaneOp> {
    let ebits = elem_bits(ty)?;
    if let Some(kind) = pair_kind(op, ty) {
        return Some(LaneOp::Pair(kind));
    }
    // SSE2 has no shift of single bytes.
    if ty.is_float() || ebits < 32 {
        return None;
    }
    let k = konst?;
    match op {
        BinOp::Shl | BinOp::Shr => {
            // SSE2 shifts lanes arithmetically only at 16 and 32 bits, and FIR has no kind for it.
            if !(0..i128::from(ebits)).contains(&k) || (op == BinOp::Shr && ty.signed()) {
                return None;
            }
            let kind = match (op == BinOp::Shl, ebits) {
                (true, 64) => SimdKind::Shl64,
                (true, _) => SimdKind::Shl32,
                (false, 64) => SimdKind::Shr64,
                (false, _) => SimdKind::Shr32,
            };
            Some(LaneOp::Shift(kind, k as u8))
        }
        BinOp::Mul if [3, 5, 9].contains(&k) => Some(LaneOp::ShiftAdd((k - 1).trailing_zeros() as u8)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtraction_has_both_widths() {
        assert_eq!(lane_op(BinOp::Sub, FTy::I64, None), Some(LaneOp::Pair(SimdKind::Sub64)));
        assert_eq!(lane_op(BinOp::Sub, FTy::U32, None), Some(LaneOp::Pair(SimdKind::Sub32)));
    }

    #[test]
    fn floats_and_bytes_have_lanes_but_no_shifts() {
        assert_eq!(lane_op(BinOp::Div, FTy::F64, None), Some(LaneOp::Pair(SimdKind::DivF64)));
        assert_eq!(lane_op(BinOp::Mul, FTy::F32, Some(3)), Some(LaneOp::Pair(SimdKind::MulF32)));
        assert_eq!(lane_op(BinOp::Xor, FTy::U8, None), Some(LaneOp::Pair(SimdKind::Xor)));
        assert_eq!(lane_op(BinOp::Shl, FTy::U8, Some(1)), None);
        assert_eq!(lane_op(BinOp::Mul, FTy::U8, Some(3)), None);
    }

    #[test]
    fn a_signed_right_shift_stays_scalar() {
        assert_eq!(lane_op(BinOp::Shr, FTy::I64, Some(1)), None);
        assert_eq!(lane_op(BinOp::Shr, FTy::U64, Some(1)), Some(LaneOp::Shift(SimdKind::Shr64, 1)));
    }

    #[test]
    fn shifts_need_a_constant_below_the_width() {
        assert_eq!(lane_op(BinOp::Shl, FTy::U32, None), None);
        assert_eq!(lane_op(BinOp::Shl, FTy::U32, Some(32)), None);
    }

    #[test]
    fn small_factors_become_shift_and_add() {
        assert_eq!(lane_op(BinOp::Mul, FTy::U64, Some(9)), Some(LaneOp::ShiftAdd(3)));
        assert_eq!(lane_op(BinOp::Mul, FTy::U64, Some(7)), None);
    }
}
