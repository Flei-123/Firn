// SPDX-License-Identifier: MPL-2.0
//! Indices of the form `outside + counter` (`BUF[row + j]`, `a[base + k]`) into a fixed array.
//!
//! The counter is bounded inside the loop, the other half is unknown. One test in front of the
//! loop, `outside < len - max(counter)`, is all the range analysis needs to drop the index check
//! in the copy.

use crate::fir::{BinOp, BlockId, FTy, Func, Op, Val};
use crate::fx::HashSet;
use crate::rangecheck::Ana;

/// The outside value of each such index, with the bound it has to stay below.
pub(crate) fn offset_bounds(f: &Func, region: &[BlockId], inside: &HashSet<Val>) -> Vec<(Val, i128)> {
    let checks: Vec<(BlockId, Val, u64)> = region
        .iter()
        .flat_map(|&b| f.blocks[b as usize].insts.iter().map(move |i| (b, i)))
        .filter_map(|(b, i)| match i.op {
            Op::CheckedIdx { idx, len, .. } if inside.contains(&idx) => Some((b, idx, len)),
            _ => None,
        })
        .collect();
    if checks.is_empty() {
        return Vec::new();
    }
    let ana = Ana::new(f);
    checks.iter().filter_map(|&(b, idx, len)| split(&ana, inside, b, idx, len)).collect()
}

fn split(ana: &Ana, inside: &HashSet<Val>, block: BlockId, idx: Val, len: u64) -> Option<(Val, i128)> {
    let (a, b) = match ana.op_of(idx)? {
        Op::CheckedBin { op: BinOp::Add, a, b, .. } | Op::Bin(BinOp::Add, a, b) => (*a, *b),
        _ => return None,
    };
    let (outside, counter) = match (inside.contains(&a), inside.contains(&b)) {
        (false, true) => (a, b),
        (true, false) => (b, a),
        _ => return None,
    };
    let (low, high) = ana.range_as(counter, FTy::U64, block as usize)?;
    let below = i128::from(len) - high;
    (low >= 0 && below > 0).then_some((outside, below))
}
