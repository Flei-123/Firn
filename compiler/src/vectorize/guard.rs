// SPDX-License-Identifier: MPL-2.0
//! Overflow checks of a vectorized loop. The vector loop never panics: it only proves that none
//! of the iterations it covers would have panicked. Otherwise it leaves them to the scalar loop,
//! which keeps every check, so the panic happens at the same place with the same message.

use crate::fir::{BinOp, CmpOp, FTy, Op, Val};
use crate::simd::SimdKind;
use crate::vectorize::build::Em;
use crate::vectorize::Plan;

/// The top bit of a constant operand in its lane.
pub(crate) fn sign_of(plan: &Plan, v: Val) -> Option<bool> {
    let v = plan.rep.get(&v).copied().unwrap_or(v);
    plan.consts.get(&v).map(|&k| (k >> (plan.ebits - 1)) & 1 == 1)
}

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

    /// A vector with the top bit set in every lane where `r = a op b` overflowed. `signs` are
    /// the sign bits of `a` and `b` where one is the same known constant in every lane.
    pub(crate) fn bits(self, em: &mut Em, a: Val, b: Val, r: Val, signs: (Option<bool>, Option<bool>)) -> Val {
        // addition commutes, so a constant first operand counts too
        let adds = matches!(self, Overflow::SignedAdd | Overflow::UnsignedAdd);
        let (a, b, b_negative) = match signs {
            (Some(na), None) if adds => (b, a, Some(na)),
            (_, sb) => (a, b, sb),
        };
        if let Some(bits) = b_negative.and_then(|negative| self.bits_by_constant(em, a, r, negative)) {
            return bits;
        }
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

    /// With the sign of `b` known, only one way of `a` crossing to `r` is an overflow (or carry,
    /// or borrow): one `andnot` instead of two to four operations and their copies.
    fn bits_by_constant(self, em: &mut Em, a: Val, r: Val, negative: bool) -> Option<Val> {
        // `andnot(x, y)` is `!x & y`.
        let rose = (a, r);
        let fell = (r, a);
        let (x, y) = match (self, negative) {
            // sign went from clear in `a` to set in `r`
            (Overflow::SignedAdd, false) | (Overflow::SignedSub, true) | (Overflow::UnsignedSub, false) => rose,
            (Overflow::SignedAdd, true) | (Overflow::SignedSub, false) | (Overflow::UnsignedAdd, false) => fell,
            // an unsigned constant with the top bit set needs the general formula
            (Overflow::UnsignedAdd | Overflow::UnsignedSub, true) => return None,
        };
        Some(em.vector(SimdKind::AndNot, x, y))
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
        em.splat_word(word)
    });
    SumBound { bias, outside }
}

/// The top bit of every lane, as one 64-bit half of a vector.
fn top_bits(ebits: u32) -> u64 {
    if ebits == 64 {
        1 << 63
    } else {
        0x8000_0000_8000_0000
    }
}

/// Not zero when some lane of the mask has its top bit set.
pub(crate) fn top_bit_somewhere(em: &mut Em, mask: Val, ebits: u32) -> Val {
    // The aarch64 allocator does not take a function with a move mask.
    if !crate::target::x86_64_machine() {
        let top = em.make_const(FTy::U64, i128::from(top_bits(ebits)));
        return forbidden_bits(em, mask, top);
    }
    let kind = if ebits == 64 { SimdKind::MoveMaskF64 } else { SimdKind::MoveMaskF32 };
    em.simd(kind, vec![mask], 0, FTy::U64)
}

/// Not zero when some 64-bit word of the mask has a bit of `forbidden`.
pub(crate) fn forbidden_bits(em: &mut Em, mask: Val, forbidden: Val) -> Val {
    let halves = match em.f.val_ty(mask) {
        FTy::V256 => vec![0, 1].into_iter().map(|h| em.simd(SimdKind::Half, vec![mask], h, FTy::V128)).collect(),
        _ => vec![mask],
    };
    let mut both: Option<Val> = None;
    for half in halves {
        for lane in 0..2 {
            let word = em.simd(SimdKind::GetU64, vec![half], lane, FTy::U64);
            both = Some(either(em, both, word));
        }
    }
    let zero = em.make_const(FTy::U64, 0);
    em.op(FTy::U64, Op::Bin(BinOp::And, both.unwrap_or(zero), forbidden))
}

fn either(em: &mut Em, a: Option<Val>, b: Val) -> Val {
    a.map_or(b, |a| em.op(FTy::U64, Op::Bin(BinOp::Or, a, b)))
}

/// True when one of the words is not zero.
pub(crate) fn failed(em: &mut Em, hits: &[Val]) -> Val {
    let mut all: Option<Val> = None;
    for &hit in hits {
        all = Some(either(em, all, hit));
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
