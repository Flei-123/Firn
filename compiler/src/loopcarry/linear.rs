// SPDX-License-Identifier: MPL-2.0
//! Addresses as linear forms `sum(factor * value) + offset`, modulo 2^64.

use crate::fir::{BinOp, FTy, Func, Inst, Op, Val, WrapSatKind};
use crate::fx::HashMap;
use std::collections::BTreeMap;

const MAX_DEPTH: usize = 12;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Linear {
    terms: BTreeMap<Val, i64>,
    offset: i64,
}

impl Linear {
    fn value(v: Val) -> Linear {
        Linear { terms: BTreeMap::from([(v, 1)]), offset: 0 }
    }

    fn constant(offset: i64) -> Linear {
        Linear { terms: BTreeMap::new(), offset }
    }

    fn as_constant(&self) -> Option<i64> {
        self.terms.is_empty().then_some(self.offset)
    }

    fn plus(mut self, other: &Linear, factor: i64) -> Linear {
        self.offset = self.offset.wrapping_add(other.offset.wrapping_mul(factor));
        for (v, k) in &other.terms {
            let sum = self.terms.entry(*v).or_default();
            *sum = sum.wrapping_add(k.wrapping_mul(factor));
        }
        self.terms.retain(|_, k| *k != 0);
        self
    }

    /// `self - other` if that is the same number in every run.
    pub(super) fn distance(&self, other: &Linear) -> Option<i64> {
        self.clone().plus(other, -1).as_constant()
    }

    /// Replaces every value by the form `of` gives for it.
    pub(super) fn map(&self, of: impl Fn(Val) -> Option<Linear>) -> Option<Linear> {
        self.terms.iter().try_fold(Linear::constant(self.offset), |sum, (v, k)| Some(sum.plus(&of(*v)?, *k)))
    }
}

/// A result is the exact sum or product only in the width of an address. A
/// checked operation either yields that or does not return.
fn is_wide(ty: FTy) -> bool {
    matches!(ty, FTy::U64 | FTy::I64 | FTy::Ptr)
}

/// The operands of a linear operation; `None` for any other.
fn operands(i: &Inst) -> Option<(BinOp, Val, Val)> {
    match i.op {
        _ if !is_wide(i.ty) => None,
        Op::PtrAdd { base, off } => Some((BinOp::Add, base, off)),
        Op::Bin(op, a, b)
        | Op::CheckedBin { op, a, b, .. }
        | Op::BinWrapSat { kind: WrapSatKind::Wrap, op, a, b } => {
            matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Shl).then_some((op, a, b))
        }
        _ => None,
    }
}

pub(super) fn is_linear(i: &Inst) -> bool {
    matches!(i.op, Op::Const(_)) || operands(i).is_some()
}

pub(super) struct Forms<'f> {
    defs: HashMap<Val, &'f Inst>,
}

impl<'f> Forms<'f> {
    pub(super) fn new(f: &'f Func) -> Forms<'f> {
        Forms { defs: f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| Some((i.dst?, i))).collect() }
    }

    pub(super) fn of(&self, v: Val) -> Linear {
        self.expand(v, MAX_DEPTH)
    }

    fn expand(&self, v: Val, depth: usize) -> Linear {
        let known = self.defs.get(&v).filter(|_| depth > 0).and_then(|i| self.expand_inst(i, depth - 1));
        known.unwrap_or_else(|| Linear::value(v))
    }

    fn expand_inst(&self, i: &Inst, depth: usize) -> Option<Linear> {
        if let Op::Const(c) = i.op {
            return is_wide(i.ty).then(|| Linear::constant(c as i64));
        }
        let (op, a, b) = operands(i)?;
        let (a, b) = (self.expand(a, depth), self.expand(b, depth));
        match op {
            BinOp::Add => Some(a.plus(&b, 1)),
            BinOp::Sub => Some(a.plus(&b, -1)),
            BinOp::Mul => match (a.as_constant(), b.as_constant()) {
                (_, Some(k)) => Some(Linear::default().plus(&a, k)),
                (Some(k), _) => Some(Linear::default().plus(&b, k)),
                _ => None,
            },
            BinOp::Shl => {
                let bits = b.as_constant().filter(|k| (0..64).contains(k))?;
                Some(Linear::default().plus(&a, 1i64 << bits))
            }
            _ => None,
        }
    }
}
