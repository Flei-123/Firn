// SPDX-License-Identifier: MPL-2.0
//! What an index check proves about its operand for the REST OF ITS OWN BLOCK.
//!
//! The range analysis keeps facts per block and only hands them to dominated blocks, so
//! `a[i] = x; i = i + 1` (one block) would keep the overflow check of the counter. A failed check
//! never returns, so every instruction behind it may rely on the index being in bounds.

use crate::fir::{FTy, Inst, Op, Val};
use crate::fx::HashMap;
use crate::rangecheck::{Range, MAX_OBJECT_LEN};

/// Facts of one block, filled instruction by instruction in program order.
#[derive(Default)]
pub(crate) struct BlockFacts {
    known: HashMap<Val, Range>,
}

impl BlockFacts {
    /// To be called AFTER `inst` was looked at: its check holds only for what follows.
    pub(crate) fn record(&mut self, inst: &Inst, ty_of: impl Fn(Val) -> FTy) {
        let (idx, last) = match &inst.op {
            Op::CheckedIdx { idx, len, .. } if *len > 0 => (*idx, i128::from(*len) - 1),
            // A run-time length is only bounded by the size of an object.
            Op::CheckedIdxV { idx, .. } if matches!(ty_of(*idx), FTy::U64 | FTy::I64) => (*idx, MAX_OBJECT_LEN),
            _ => return,
        };
        for v in [Some(idx), inst.dst].into_iter().flatten() {
            let r = self.known.entry(v).or_insert((0, last));
            r.1 = r.1.min(last);
        }
    }

    /// `r` (the interval of `v` from the dominating blocks) narrowed by the checks of this block.
    pub(crate) fn narrow(&self, v: Val, r: Range) -> Range {
        match self.known.get(&v) {
            // An empty intersection means unreachable code: claim nothing there.
            Some(&(lo, hi)) if r.0.max(lo) <= r.1.min(hi) => (r.0.max(lo), r.1.min(hi)),
            _ => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(idx: Val, dst: Val, len: u64) -> Inst {
        Inst::new(Some(dst), FTy::U64, Op::CheckedIdx { idx, len, msg: "x".into() })
    }

    #[test]
    fn a_check_narrows_its_index_and_result() {
        let mut facts = BlockFacts::default();
        let full = (0, i128::from(u64::MAX));
        assert_eq!(facts.narrow(1, full), full);
        facts.record(&check(1, 2, 24), |_| FTy::U64);
        assert_eq!(facts.narrow(1, full), (0, 23));
        assert_eq!(facts.narrow(2, full), (0, 23));
        assert_eq!(facts.narrow(3, full), full);
    }

    #[test]
    fn the_shorter_of_two_checks_wins() {
        let mut facts = BlockFacts::default();
        facts.record(&check(1, 2, 8), |_| FTy::U64);
        facts.record(&check(1, 3, 24), |_| FTy::U64);
        assert_eq!(facts.narrow(1, (0, 100)), (0, 7));
    }
}
