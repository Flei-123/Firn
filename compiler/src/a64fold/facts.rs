// SPDX-License-Identifier: GPL-2.0-only
//! What the folding rules ask about a function: definitions, use counts, constants.

use crate::fir::{FTy, Func, Inst, Op, Val};
use crate::fx::HashMap;

pub(super) type Spot = (usize, usize);

/// Blocks looked at to find out whether a value changes between two places.
const MAX_WALK: usize = 24;

pub(super) struct Facts<'a> {
    pub f: &'a Func,
    pub uses: Vec<u32>,
    pub consts: &'a HashMap<Val, i128>,
    pub depth: Vec<u32>,
    preds: Vec<Vec<usize>>,
    defs: Vec<u32>,
    /// the definition of a value, if it has exactly one
    site: Vec<Option<Spot>>,
}

impl<'a> Facts<'a> {
    pub(super) fn new(f: &'a Func, consts: &'a HashMap<Val, i128>) -> Facts<'a> {
        let defs = crate::usecount::definitions(f);
        let mut site = vec![None; f.val_types.len()];
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                if let Some(d) = i.dst {
                    site[d as usize] = (defs[d as usize] == 1).then_some((bi, ii));
                }
            }
        }
        Facts { f, uses: crate::usecount::counts(f), consts, depth: crate::regalloc::natural_loop_depth(f), preds: crate::mem2reg::preds(f), defs, site }
    }

    pub(super) fn def(&self, v: Val) -> Option<(Spot, &'a Inst)> {
        let (b, i) = (*self.site.get(v as usize)?)?;
        Some(((b, i), &self.f.blocks[b].insts[i]))
    }

    pub(super) fn used_once(&self, v: Val) -> bool {
        self.uses[v as usize] == 1
    }

    /// Does `v` still hold at `to` what it held at `from`? `from` dominates `to`.
    pub(super) fn unchanged(&self, v: Val, from: Spot, to: Spot) -> bool {
        let writes = self.defs[v as usize] + u32::from((v as usize) < self.f.params.len());
        writes == 1
            || if from.0 == to.0 && from.1 < to.1 {
                self.untouched(v, from.0, from.1..to.1)
            } else {
                self.untouched(v, to.0, 0..to.1)
                    && self.untouched(v, from.0, from.1..self.f.blocks[from.0].insts.len())
                    && self.untouched_between(v, from.0, to.0)
            }
    }

    fn untouched(&self, v: Val, block: usize, range: std::ops::Range<usize>) -> bool {
        self.f.blocks[block].insts[range].iter().all(|i| i.dst != Some(v))
    }

    /// No block on a way from `from` to `to` writes `v`. Walks backwards from `to`; every way ends at `from`, which
    /// dominates it.
    fn untouched_between(&self, v: Val, from: usize, to: usize) -> bool {
        let mut open = self.preds[to].clone();
        let mut seen: Vec<usize> = Vec::new();
        while let Some(b) = open.pop() {
            if b == from || seen.contains(&b) {
                continue;
            }
            if seen.len() == MAX_WALK || !self.untouched(v, b, 0..self.f.blocks[b].insts.len()) {
                return false;
            }
            seen.push(b);
            open.extend(&self.preds[b]);
        }
        true
    }

    /// `v = x + y` in 64 bits, with a constant operand on the right.
    pub(super) fn as_sum(&self, v: Val) -> Option<(Spot, Val, Val)> {
        let (at, i) = self.def(v)?;
        match &i.op {
            Op::PtrAdd { base, off } => Some((at, *base, *off)),
            Op::Bin(crate::fir::BinOp::Add, x, y) if i.ty.bits() == 64 && !i.ty.is_float() => {
                let swap = self.consts.contains_key(x) && !self.consts.contains_key(y);
                Some(if swap { (at, *y, *x) } else { (at, *x, *y) })
            }
            _ => None,
        }
    }
}

pub(super) fn is_word(t: FTy) -> bool {
    !t.is_float() && t.bits() == 64
}
