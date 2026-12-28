// SPDX-License-Identifier: MPL-2.0
//! Lanes that hold no memory but a value that grows by the same amount in every iteration, such
//! as the `i * 8` that is stored in `a[i] = i * 8`. They start as `x, x+f, x+2f, ...` and each
//! vector is the one before it plus `lanes * f`.

use crate::fir::{BinOp, FTy, Val};
use crate::simd::SimdKind;
use crate::vectorize::build::Em;
use crate::vectorize::ops::pair_kind;
use crate::vectorize::{Cls, Plan};

/// A value `i * factor + rest` in 64 bits, where `rest` does not change in the loop. All of it
/// wraps, so it stays true for the low bits of a narrower type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Linear {
    pub val: Val,
    pub factor: u64,
}

pub(crate) fn factor(cls: Cls) -> Option<u64> {
    match cls {
        Cls::Inv => Some(0),
        Cls::Iv(_) => Some(1),
        Cls::Idx(_, e) | Cls::Addr(_, _, e) => Some(e),
        Cls::Linear(f) => Some(f),
        Cls::Vec | Cls::Acc | Cls::AccNext => None,
    }
}

/// The class of `a op b` when it is linear again. `known` is the value of `b` when it is known.
pub(crate) fn combine(op: BinOp, a: Cls, b: Cls, known: Option<i128>) -> Option<Cls> {
    let (fa, fb) = (factor(a)?, factor(b)?);
    let f = match op {
        BinOp::Add => fa.wrapping_add(fb),
        BinOp::Sub => fa.wrapping_sub(fb),
        BinOp::Mul if fb == 0 => fa.wrapping_mul(known? as u64),
        BinOp::Shl if fb == 0 => match known? {
            k @ 0..=63 => fa << k,
            _ => return None,
        },
        _ => return None,
    };
    Some(Cls::Linear(f))
}

/// A cast keeps the low bits. Only those of a linear value are known, so it must not get wider.
pub(crate) fn cast(c: Cls, from: FTy, to: FTy) -> Option<Cls> {
    let keeps = from.is_int() && to.is_int() && to.bits() <= from.bits();
    keeps.then(|| factor(c).map(Cls::Linear))?
}

/// The class of an operand of a lane operation: a linear value gets lanes of its own.
pub(crate) fn as_lanes(linear: &mut Vec<Linear>, val: Val, c: Cls) -> Cls {
    let Some(factor) = factor(c) else { return c };
    if c == Cls::Inv {
        return c;
    }
    if !linear.iter().any(|l| l.val == val) {
        linear.push(Linear { val, factor });
    }
    Cls::Vec
}

/// What one linear value needs in front of the loop: its first vector, and what is added to get
/// from one vector to the next.
pub(crate) struct Start {
    pub first: Val,
    pub step: Val,
}

pub(crate) fn lane_type(ebits: u32) -> FTy {
    match ebits {
        64 => FTy::U64,
        32 => FTy::U32,
        _ => FTy::U8,
    }
}

pub(crate) fn start(em: &mut Em, plan: &Plan, l: Linear) -> Option<Start> {
    let add = pair_kind(BinOp::Add, lane_type(plan.ebits))?;
    let begin = em.splat(plan, l.val)?;
    let offsets = lane_multiples(em, plan.ebits, l.factor);
    let first = em.vector(add, begin, offsets);
    let lanes = u64::from(em.shape.bits / plan.ebits);
    let step = em.splat_const(lanes.wrapping_mul(l.factor), plan.ebits);
    Some(Start { first, step })
}

/// `0, f, 2f, ...`, one per lane.
fn lane_multiples(em: &mut Em, ebits: u32, f: u64) -> Val {
    let per_word = 64 / ebits;
    let words: Vec<Val> = (0..em.shape.bits / 64)
        .map(|w| {
            let word = (0..per_word).fold(0, |word, l| {
                let lane = f.wrapping_mul(u64::from(w * per_word + l)) & (u64::MAX >> (64 - ebits));
                word | lane << (l * ebits)
            });
            em.make_const(FTy::U64, i128::from(word))
        })
        .collect();
    let mut halves = words.chunks(2).map(|w| w.to_vec()).collect::<Vec<_>>();
    let low = em.simd(SimdKind::FromU64, halves.remove(0), 0, FTy::V128);
    match halves.pop() {
        None => low,
        Some(high) => {
            let high = em.simd(SimdKind::FromU64, high, 0, FTy::V128);
            em.simd(SimdKind::Join, vec![low, high], 0, FTy::V256)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_and_products_stay_linear() {
        let (i, inv) = (Cls::Iv(0), Cls::Inv);
        assert_eq!(combine(BinOp::Add, i, inv, None), Some(Cls::Linear(1)));
        assert_eq!(combine(BinOp::Mul, Cls::Linear(3), inv, Some(5)), Some(Cls::Linear(15)));
        assert_eq!(combine(BinOp::Shl, i, inv, Some(4)), Some(Cls::Linear(16)));
        assert_eq!(combine(BinOp::Sub, inv, i, None), Some(Cls::Linear(u64::MAX)));
    }

    #[test]
    fn unknown_factors_and_other_operations_do_not() {
        let (i, inv) = (Cls::Iv(0), Cls::Inv);
        assert_eq!(combine(BinOp::Mul, i, inv, None), None);
        assert_eq!(combine(BinOp::Mul, i, i, None), None);
        assert_eq!(combine(BinOp::Shr, i, inv, Some(1)), None);
        assert_eq!(combine(BinOp::Add, i, Cls::Vec, None), None);
    }

    #[test]
    fn casts_only_drop_bits() {
        assert_eq!(cast(Cls::Iv(0), FTy::U64, FTy::U8), Some(Cls::Linear(1)));
        assert_eq!(cast(Cls::Linear(3), FTy::U32, FTy::U64), None);
        assert_eq!(cast(Cls::Iv(0), FTy::U64, FTy::F64), None);
        assert_eq!(cast(Cls::Vec, FTy::U64, FTy::U8), None);
    }

    #[test]
    fn a_linear_value_gets_its_lanes_once() {
        let mut linear = Vec::new();
        assert_eq!(as_lanes(&mut linear, 7, Cls::Iv(0)), Cls::Vec);
        assert_eq!(as_lanes(&mut linear, 7, Cls::Iv(0)), Cls::Vec);
        assert_eq!(as_lanes(&mut linear, 8, Cls::Inv), Cls::Inv);
        assert_eq!(linear, [Linear { val: 7, factor: 1 }]);
    }
}
