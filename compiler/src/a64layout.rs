// SPDX-License-Identifier: GPL-2.0-only
//! Block layout of the aarch64 output: the shared `blockorder` passes, asked with the registers of `regalloc_a64`.

use crate::a64fold::Folds;
use crate::blockorder::Threaded;
use crate::fir::{FTy, Func, Inst, Op};
use crate::regalloc_a64::RaA64;

/// Jumps over blocks that would contain nothing but a branch. Block ids and instructions stay as they are, so
/// everything keyed by (block, instruction) in the allocation remains valid.
pub(crate) fn thread_jumps(f: &Func, folds: &Folds, ra: &RaA64) -> Option<Threaded> {
    crate::blockorder::thread_empty_blocks(f, &|i| emits_no_code(folds, ra, i))
}

pub(crate) fn order(f: &Func, threaded: Option<&Threaded>) -> Vec<usize> {
    let mut order = crate::blockorder::order(f).unwrap_or_else(|| (0..f.blocks.len()).collect());
    if let Some(t) = threaded {
        order.retain(|&b| !t.dead[b]);
    }
    order
}

fn emits_no_code(folds: &Folds, ra: &RaA64, i: &Inst) -> bool {
    let Some(d) = i.dst else { return false };
    if folds.is_folded(Some(d)) || (matches!(i.op, Op::Const(_)) && ra.imm(d).is_some()) {
        return true;
    }
    match folds.as_move(i) {
        Some(s) if i.ty == FTy::V128 => ra.vreg(d).is_some() && ra.vreg(d) == ra.vreg(s),
        Some(s) if i.ty.is_float() => ra.freg(d).is_some() && ra.freg(d) == ra.freg(s),
        Some(s) => ra.reg(d).is_some() && ra.reg(d) == ra.reg(s),
        None => false,
    }
}
