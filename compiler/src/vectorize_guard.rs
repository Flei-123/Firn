// SPDX-License-Identifier: MPL-2.0
//! Overflow checks of a vectorized loop. The vector loop never panics: it only proves that none
//! of the iterations it covers would have panicked. Otherwise it leaves them to the scalar loop,
//! which keeps every check, so the panic happens at the same place with the same message.

use crate::fir::{BinOp, CmpOp, FTy, Op, Val};
use crate::simd::SimdKind;
use crate::vectorize_build::Em;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Overflow {
    SignedAdd,
    SignedSub,
    UnsignedAdd,
    UnsignedSub,
}

impl Overflow {
    /// Only lanes whose top bit `movmskps` can read (32 and 64 bits).
    pub(crate) fn of(op: BinOp, ty: FTy) -> Option<Overflow> {
        if !matches!(ty, FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64) {
            return None;
        }
        match (op, ty.signed()) {
            (BinOp::Add, true) => Some(Overflow::SignedAdd),
            (BinOp::Sub, true) => Some(Overflow::SignedSub),
            (BinOp::Add, false) => Some(Overflow::UnsignedAdd),
            (BinOp::Sub, false) => Some(Overflow::UnsignedSub),
            _ => None,
        }
    }

    /// A vector with the top bit set in every lane where `r = a op b` overflowed.
    pub(crate) fn bits(self, em: &mut Em, a: Val, b: Val, r: Val) -> Val {
        match self {
            Overflow::SignedAdd => {
                let x = em.vector(SimdKind::Xor, a, r);
                let y = em.vector(SimdKind::Xor, b, r);
                em.vector(SimdKind::And, x, y)
            }
            Overflow::SignedSub => {
                let x = em.vector(SimdKind::Xor, a, b);
                let y = em.vector(SimdKind::Xor, a, r);
                em.vector(SimdKind::And, x, y)
            }
            // carry out of the top bit: (a & b) | ((a | b) & !r)
            Overflow::UnsignedAdd => {
                let both = em.vector(SimdKind::And, a, b);
                let one = em.vector(SimdKind::Or, a, b);
                let lost = em.vector(SimdKind::AndNot, r, one);
                em.vector(SimdKind::Or, both, lost)
            }
            // borrow: (!a & b) | (!(a ^ b) & r)
            Overflow::UnsignedSub => {
                let low = em.vector(SimdKind::AndNot, a, b);
                let differ = em.vector(SimdKind::Xor, a, b);
                let passed = em.vector(SimdKind::AndNot, differ, r);
                em.vector(SimdKind::Or, low, passed)
            }
        }
    }
}

/// The range every added value has to be in, so that no order of the additions can overflow.
/// A vector sum adds in another order than the scalar loop, so a per-lane overflow test would
/// not tell whether a prefix of the scalar sum overflows.
pub(crate) struct SumBound {
    /// Added to each value of a signed sum, so that one unsigned range test covers both ends.
    pub bias: Option<Val>,
    /// The bits a (biased) value must not have, replicated to all lanes of a `u64`.
    pub outside: Val,
}

fn require(em: &mut Em, a: Val, b: Val) {
    let ok = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a, b });
    em.require(ok);
}

/// `2^bits(count)`: the smallest power of two above `count`.
fn power_above(em: &mut Em, count: Val) -> Val {
    let mut m = count;
    for k in [1, 2, 4, 8, 16, 32] {
        let by = em.make_const(FTy::U64, k);
        let shifted = em.op(FTy::U64, Op::Bin(BinOp::Shr, m, by));
        m = em.op(FTy::U64, Op::Bin(BinOp::Or, m, shifted));
    }
    let one = em.make_const(FTy::U64, 1);
    em.op(FTy::U64, Op::Bin(BinOp::Add, m, one))
}

/// Emitted in front of the vector loop, which will add `count` values to `init`. Leaves for the
/// scalar loop when `init` or `count` is too large for any bound to hold.
///
/// With `width` bits, `count < span = 2^L` and a signed sum: `|init| <= 2^(width-2)` and every
/// `|x| <= 2^(width-2) / span` keep every prefix within `2^(width-1)`. Unsigned: `init` below
/// `2^(width-1)` and `x` below `2^(width-1) / span` keep it below `2^width`.
pub(crate) fn sum_bound(em: &mut Em, ty: FTy, ebits: u32, count: Val, init: Val) -> SumBound {
    let signed = ty.signed();
    let width = i128::from(ebits);
    let most = em.make_const(FTy::U64, 1i128 << (width - 3));
    require(em, count, most);
    let init = em.widen(init, ty);
    let half = em.make_const(FTy::U64, 1i128 << (width - 1));
    let room = 1i128 << (width - if signed { 2 } else { 1 });
    let room = em.make_const(FTy::U64, room);
    if signed {
        let moved = em.op(FTy::U64, Op::Bin(BinOp::Add, init, room));
        require(em, moved, half);
    } else {
        require(em, init, half);
    }
    let span = power_above(em, count);
    let bound = em.op(FTy::U64, Op::Bin(BinOp::Div, room, span));
    let limit = if signed { em.op(FTy::U64, Op::Bin(BinOp::Add, bound, bound)) } else { bound };
    let zero = em.make_const(FTy::U64, 0);
    let outside = em.op(FTy::U64, Op::Bin(BinOp::Sub, zero, limit));
    let outside = em.copy_to_lanes(outside, ebits);
    let bias = signed.then(|| {
        let word = em.copy_to_lanes(bound, ebits);
        em.simd(SimdKind::FromU64, vec![word, word], 0, FTy::V128)
    });
    SumBound { bias, outside }
}

/// The top bit of every lane, as one 64-bit half of a vector.
pub(crate) fn top_bits(ebits: u32) -> u64 {
    if ebits == 64 {
        1 << 63
    } else {
        0x8000_0000_8000_0000
    }
}

/// True when some lane of a mask has one of the bits of its word set. `GetU64` rather than
/// `movmskps`, because the register allocator takes a function with it.
pub(crate) fn failed(em: &mut Em, masks: &[(Val, Val)]) -> Val {
    let mut all: Option<Val> = None;
    for &(mask, forbidden) in masks {
        let low = em.simd(SimdKind::GetU64, vec![mask], 0, FTy::U64);
        let high = em.simd(SimdKind::GetU64, vec![mask], 1, FTy::U64);
        let both = em.op(FTy::U64, Op::Bin(BinOp::Or, low, high));
        let hit = em.op(FTy::U64, Op::Bin(BinOp::And, both, forbidden));
        all = Some(match all {
            None => hit,
            Some(a) => em.op(FTy::U64, Op::Bin(BinOp::Or, a, hit)),
        });
    }
    let zero = em.make_const(FTy::U64, 0);
    let all = all.unwrap_or(zero);
    em.op(FTy::Bool, Op::Cmp { op: CmpOp::Ne, ty: FTy::U64, a: all, b: zero })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_adding_and_subtracting_full_lanes_has_a_vector_check() {
        assert_eq!(Overflow::of(BinOp::Add, FTy::I64), Some(Overflow::SignedAdd));
        assert_eq!(Overflow::of(BinOp::Sub, FTy::U32), Some(Overflow::UnsignedSub));
        assert_eq!(Overflow::of(BinOp::Mul, FTy::I64), None);
        assert_eq!(Overflow::of(BinOp::Add, FTy::U8), None);
    }
}
