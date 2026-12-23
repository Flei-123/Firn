// SPDX-License-Identifier: MPL-2.0
//! `0 <= v` for signed values, by induction over loop phis.
use crate::fir::{BinOp, CmpOp, FTy, Op, Val};
use crate::rangecheck::{invert, Ana};

const MAX_STEPS: usize = 48;
const MAX_PHI_OPERANDS: usize = 4;
const MIN_NO_WRAP_BITS: u32 = 32;

/// What a plain (wrapping) `x + step` is allowed to assume.
#[derive(Clone, Copy, PartialEq)]
enum Wrap {
    /// A counter of at least 32 bits does not run around: good enough where a
    /// bounds check still stands behind the proof.
    Unlikely,
    /// The interval of `x` has to rule the wrap out: the proof REPLACES a check.
    Excluded,
}

struct Induction {
    /// phis that are being proved right now
    assume: Vec<Val>,
    budget: usize,
    wrap: Wrap,
}

impl Induction {
    fn new(wrap: Wrap) -> Induction {
        Induction { assume: Vec::new(), budget: MAX_STEPS, wrap }
    }
}

impl<'a> Ana<'a> {
    pub(crate) fn nonneg_induct(&self, v: Val, at: usize) -> bool {
        self.nonneg_step(v, self.f.val_ty(v), at, &mut Induction::new(Wrap::Unlikely))
    }

    /// `0 <= v`, `v` read as the signed type `ty`; strong enough to drop a
    /// bounds check.
    pub(crate) fn nonneg_proven(&self, v: Val, ty: FTy, at: usize) -> bool {
        self.nonneg_step(v, ty, at, &mut Induction::new(Wrap::Excluded))
    }

    fn nonneg_step(&self, v: Val, ty: FTy, at: usize, ind: &mut Induction) -> bool {
        if self.f.is_secret(v) {
            return false;
        }
        // The assumption is about the value in its own type.
        if self.f.val_ty(v) == ty && ind.assume.contains(&v) {
            return true;
        }
        if ind.budget == 0 {
            return false;
        }
        ind.budget -= 1;
        if self.range_as(v, ty, at).map_or(false, |r| r.0 >= 0) {
            return true;
        }
        if self.f.val_ty(v) != ty {
            return false;
        }
        let mark = ind.assume.len();
        let proven = self.nonneg_by_definition(v, at, ind) || self.nonneg_by_fact(v, at, ind);
        if !proven {
            ind.assume.truncate(mark);
        }
        proven
    }

    fn const_of(&self, v: Val) -> Option<i128> {
        match self.op_of(v) {
            Some(Op::Const(c)) => Some(*c),
            _ => None,
        }
    }

    fn nonneg_by_definition(&self, v: Val, at: usize, ind: &mut Induction) -> bool {
        let ty = self.f.val_ty(v);
        match self.op_of(v) {
            Some(Op::Phi { incoming }) => {
                if incoming.is_empty() || incoming.len() > MAX_PHI_OPERANDS {
                    return false;
                }
                ind.assume.push(v);
                incoming.iter().all(|&(pb, val)| {
                    (pb as usize) < self.f.blocks.len() && self.nonneg_step(val, ty, pb as usize, ind)
                })
            }
            Some(op @ (Op::Bin(BinOp::Add, a, b) | Op::CheckedBin { op: BinOp::Add, a, b, .. })) => {
                let (x, step) = match (self.const_of(*a), self.const_of(*b)) {
                    (None, Some(c)) => (*a, c),
                    (Some(c), None) => (*b, c),
                    _ => return false,
                };
                step >= 0
                    && (matches!(op, Op::CheckedBin { .. }) || self.cannot_wrap(v, x, step, ind.wrap))
                    && self.nonneg_step(x, ty, at, ind)
            }
            Some(Op::Cast { src, from }) => {
                from.signed() && from.bits() <= ty.bits() && self.nonneg_step(*src, *from, at, ind)
            }
            _ => false,
        }
    }

    /// `sum = x + step` stays inside its type.
    fn cannot_wrap(&self, sum: Val, x: Val, step: i128, wrap: Wrap) -> bool {
        let ty = self.f.val_ty(sum);
        if wrap == Wrap::Unlikely {
            return ty.bits() >= MIN_NO_WRAP_BITS;
        }
        let max = (1i128 << (ty.bits() - 1)) - 1;
        self.block_of(sum)
            .and_then(|home| self.range_as(x, ty, home))
            .map_or(false, |r| r.1 + step <= max)
    }

    fn nonneg_by_fact(&self, v: Val, at: usize, ind: &mut Induction) -> bool {
        let ty = self.f.val_ty(v);
        self.lower_bounds_of(v, ty, at)
            .into_iter()
            .any(|small| small != v && self.nonneg_step(small, ty, at, ind))
    }

    /// What a signed comparison of type `ty` puts below `big_val` in block `at`.
    fn lower_bounds_of(&self, big_val: Val, ty: FTy, at: usize) -> Vec<Val> {
        let mut out = Vec::new();
        let facts = match self.facts.get(at) {
            Some(f) => f,
            None => return out,
        };
        for &(cond, truth) in facts {
            let (op, cty, a, b) = match self.cmps.get(&cond) {
                Some(c) => *c,
                None => continue,
            };
            if !cty.signed() || cty != ty {
                continue;
            }
            let op = if truth { op } else { invert(op) };
            let (small, big) = match op {
                CmpOp::Lt | CmpOp::Le => (a, b),
                CmpOp::Gt | CmpOp::Ge => (b, a),
                _ => continue,
            };
            if big == big_val {
                out.push(small);
            }
        }
        out
    }
}
