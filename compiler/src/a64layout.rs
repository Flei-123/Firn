// SPDX-License-Identifier: GPL-2.0-only
//! Block layout of the aarch64 output: the shared `blockorder` passes, asked with the registers of `regalloc_a64`.

use crate::a64fold::Folds;
use crate::blockorder::Threaded;
use crate::fir::{BlockId, FTy, Func, Inst, Op, Term};
use crate::regalloc_a64::RaA64;

/// Jumps over blocks that would contain nothing but a branch. Block ids and instructions stay as they are, so
/// everything keyed by (block, instruction) in the allocation remains valid.
pub(crate) fn thread_jumps(f: &Func, folds: &Folds, ra: &RaA64) -> Option<Threaded> {
    crate::blockorder::thread_empty_blocks(f, &|i| emits_no_code(folds, ra, i))
}

/// A loop condition longer than this is not worth a second copy.
const MAX_REPEATED_CONDITION: usize = 8;

pub(crate) struct Layout {
    /// blocks in the order of the output
    pub order: Vec<usize>,
    /// short condition inside a loop: may stand at every place that jumps to it
    repeatable: Vec<bool>,
    depth: Vec<u32>,
}

/// The two ways out of a block.
pub(crate) struct Targets {
    pub then_bb: BlockId,
    pub else_bb: BlockId,
    pub then_is_hot: bool,
}

impl Layout {
    pub(crate) fn new(f: &Func, threaded: Option<&Threaded>) -> Layout {
        let mut order = crate::blockorder::order(f).unwrap_or_else(|| (0..f.blocks.len()).collect());
        if let Some(t) = threaded {
            order.retain(|&b| !t.dead[b]);
        }
        let depth = crate::regalloc::natural_loop_depth(f);
        let repeatable = f
            .blocks
            .iter()
            .zip(&depth)
            .map(|(b, &d)| d > 0 && b.insts.len() <= MAX_REPEATED_CONDITION && matches!(b.term, Term::BrCond { .. }))
            .collect();
        Layout { order, repeatable, depth }
    }

    /// `from` jumps to `to`: test the condition right here instead, which saves a jump in every round.
    pub(crate) fn repeats_condition(&self, from: usize, to: usize) -> bool {
        self.repeatable[to] && self.depth[from] > 0
    }

    pub(crate) fn hot_first(&self, then_bb: BlockId, else_bb: BlockId) -> Targets {
        let then_is_hot = self.depth[then_bb as usize] >= self.depth[else_bb as usize];
        Targets { then_bb, else_bb, then_is_hot }
    }
}

fn emits_no_code(folds: &Folds, ra: &RaA64, i: &Inst) -> bool {
    let Some(d) = i.dst else { return false };
    if folds.is_folded(Some(d)) || (matches!(i.op, Op::Const(_)) && ra.is_rebuilt(d)) {
        return true;
    }
    match folds.as_move(i) {
        Some(s) if i.ty == FTy::V128 => ra.vreg(d).is_some() && ra.vreg(d) == ra.vreg(s),
        Some(s) if i.ty.is_float() => ra.freg(d).is_some() && ra.freg(d) == ra.freg(s),
        Some(s) => ra.reg(d).is_some() && ra.reg(d) == ra.reg(s),
        None => false,
    }
}
