// SPDX-License-Identifier: MPL-2.0
use crate::fir::{BinOp, CmpOp, Op, Val};
use crate::rangecheck::{invert, Ana, DEPTH};

const MAX_STEPS: usize = 48;
const MAX_PHI_OPERANDS: usize = 4;
const MIN_NO_WRAP_BITS: u32 = 32;

impl<'a> Ana<'a> {
    pub(crate) fn nonneg_induct(&self, v: Val, at: usize) -> bool {
        let mut assume: Vec<Val> = Vec::new();
        let mut budget = MAX_STEPS;
        self.nonneg_step(v, at, &mut assume, &mut budget)
    }

    fn nonneg_step(&self, v: Val, at: usize, assume: &mut Vec<Val>, budget: &mut usize) -> bool {
        if assume.contains(&v) {
            return true;
        }
        if self.f.is_secret(v) || *budget == 0 {
            return false;
        }
        *budget -= 1;
        if self.range(v, at, DEPTH).map_or(false, |r| r.0 >= 0) {
            return true;
        }
        let mark = assume.len();
        let proven = self.nonneg_by_definition(v, at, assume, budget)
            || self.nonneg_by_fact(v, at, assume, budget);
        if !proven {
            assume.truncate(mark);
        }
        proven
    }

    fn const_of(&self, v: Val) -> Option<i128> {
        match self.op_of(v) {
            Some(Op::Const(c)) => Some(*c),
            _ => None,
        }
    }

    fn nonneg_by_definition(&self, v: Val, at: usize, assume: &mut Vec<Val>, budget: &mut usize) -> bool {
        match self.op_of(v) {
            Some(Op::Phi { incoming }) => {
                if incoming.is_empty() || incoming.len() > MAX_PHI_OPERANDS {
                    return false;
                }
                assume.push(v);
                incoming.iter().all(|&(pb, val)| {
                    (pb as usize) < self.f.blocks.len() && self.nonneg_step(val, pb as usize, assume, budget)
                })
            }
            Some(Op::Bin(BinOp::Add, a, b)) | Some(Op::CheckedBin { op: BinOp::Add, a, b, .. }) => {
                let (x, step) = match (self.const_of(*a), self.const_of(*b)) {
                    (None, Some(c)) => (*a, c),
                    (Some(c), None) => (*b, c),
                    _ => return false,
                };
                step >= 0
                    && self.f.val_ty(v).bits() >= MIN_NO_WRAP_BITS
                    && self.nonneg_step(x, at, assume, budget)
            }
            Some(Op::Cast { src, .. }) => {
                let from = self.f.val_ty(*src);
                from.signed() && from.bits() <= self.f.val_ty(v).bits() && self.nonneg_step(*src, at, assume, budget)
            }
            _ => false,
        }
    }

    fn nonneg_by_fact(&self, v: Val, at: usize, assume: &mut Vec<Val>, budget: &mut usize) -> bool {
        self.lower_bounds_of(v, at)
            .into_iter()
            .any(|small| small != v && self.nonneg_step(small, at, assume, budget))
    }

    fn lower_bounds_of(&self, big_val: Val, at: usize) -> Vec<Val> {
        let mut out = Vec::new();
        let facts = match self.facts.get(at) {
            Some(f) => f,
            None => return out,
        };
        for &(cond, truth) in facts {
            let (op, ty, a, b) = match self.cmps.get(&cond) {
                Some(c) => *c,
                None => continue,
            };
            if !ty.signed() {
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
