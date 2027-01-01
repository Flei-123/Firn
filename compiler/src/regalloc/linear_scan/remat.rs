// SPDX-License-Identifier: MPL-2.0
//! Values that are cheap to get back without a register, and what that does to their spill weight.

use super::*;

// A register buys a wide constant next to nothing: from the frame it is still a plain memory
// operand. A spilled variable costs a reload in the middle of the hot path.
const CONSTANT_WEIGHT_DIVISOR: u64 = 4;

/// Integer constants too wide for an immediate operand. Only a single write site qualifies: after
/// phi elimination a value that starts as a constant may be rewritten on a back edge.
pub(super) fn wide_constants(f: &Func, imms: &HashMap<Val, i64>) -> crate::fx::HashSet<Val> {
    let mut writes: HashMap<Val, u32> = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| b.insts.iter()) {
        if let Some(d) = i.dst {
            *writes.entry(d).or_insert(0) += 1;
        }
    }
    f.blocks
        .iter()
        .flat_map(|b| b.insts.iter())
        .filter(|i| matches!(i.op, Op::Const(_)) && !i.ty.is_float())
        .filter_map(|i| i.dst)
        .filter(|d| writes[d] == 1 && !imms.contains_key(d))
        .collect()
}

pub(super) fn constant_weight(weight: u64) -> u64 {
    (weight / CONSTANT_WEIGHT_DIVISOR).max(1)
}
