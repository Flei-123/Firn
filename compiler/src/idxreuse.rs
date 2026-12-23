// SPDX-License-Identifier: MPL-2.0
//! The accesses behind an index check read the index itself, not the copy the check hands back.
//!
//! `d = checked_idx i` returns `i` unchanged. While `i` lives on (a loop counter), `d` needs a
//! register and a `mov` of its own for every access. The copy ties the access to its check, so no
//! pass may move the access in front of it; that is why this runs last, right before register
//! allocation, where nothing moves any more.
//!
//! Values may have several writers here, so the index is only read up to its next write.
//! `FIRN_NO_IDXREUSE=1` switches it off.

use crate::fir::{Block, Func, Op, Val};
use crate::fx::HashMap;

struct Copy {
    checked: Val,
    index: Val,
    reads: u32,
    open: bool,
}

/// Index and result of a check that returns its operand bit for bit.
fn checked_copy(f: &Func, op: &Op, dst: Option<Val>) -> Option<(Val, Val)> {
    let (idx, d) = match (op, dst) {
        (Op::CheckedIdx { idx, .. } | Op::CheckedIdxV { idx, .. }, Some(d)) => (*idx, d),
        _ => return None,
    };
    let full = |v: Val| f.val_types.get(v as usize).map_or(false, |t| t.bits() == 64);
    (idx != d && full(idx) && full(d)).then_some((idx, d))
}

/// The results of checks whose every reader sits behind the check and before the next write of
/// the index, each with the value to read instead.
fn replaceable(f: &Func, b: &Block, uses: &[u32], writes: &[u32]) -> HashMap<Val, Val> {
    let mut copies: Vec<Copy> = Vec::new();
    let mut buf = Vec::new();
    for i in &b.insts {
        buf.clear();
        i.op.uses(&mut buf);
        for u in &buf {
            if let Some(c) = copies.iter_mut().find(|c| c.checked == *u && c.open) {
                c.reads += 1;
            }
        }
        let Some(written) = i.dst else { continue };
        for c in copies.iter_mut().filter(|c| c.index == written) {
            c.open = false;
        }
        if let Some((idx, d)) = checked_copy(f, &i.op, i.dst) {
            if writes[d as usize] == 1 {
                let index = copies.iter().find(|c| c.checked == idx && c.open).map_or(idx, |c| c.index);
                copies.push(Copy { checked: d, index, reads: 0, open: true });
            }
        }
    }
    copies.iter().filter(|c| c.reads > 0 && c.reads == uses[c.checked as usize]).map(|c| (c.checked, c.index)).collect()
}

fn write_counts(f: &Func) -> Vec<u32> {
    let mut writes = vec![0u32; f.val_types.len()];
    for d in f.blocks.iter().flat_map(|b| b.insts.iter()).filter_map(|i| i.dst) {
        writes[d as usize] += 1;
    }
    writes
}

/// The rewritten copy of `f`, or `None` when no check has a copy to spare.
pub(crate) fn run(f: &Func) -> Option<Func> {
    let is_check = |op: &Op| matches!(op, Op::CheckedIdx { .. } | Op::CheckedIdxV { .. });
    if std::env::var_os("FIRN_NO_IDXREUSE").is_some() || !f.blocks.iter().any(|b| b.insts.iter().any(|i| is_check(&i.op))) {
        return None;
    }
    let (uses, writes) = (crate::usecount::counts(f), write_counts(f));
    let found: Vec<HashMap<Val, Val>> = f.blocks.iter().map(|b| replaceable(f, b, &uses, &writes)).collect();
    if found.iter().all(|m| m.is_empty()) {
        return None;
    }
    let mut out = f.clone();
    for (b, map) in out.blocks.iter_mut().zip(&found).filter(|(_, m)| !m.is_empty()) {
        for i in &mut b.insts {
            i.op.for_each_use_mut(|v| {
                if let Some(index) = map.get(v) {
                    *v = *index;
                }
            });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{BinOp, FTy};

    fn check(f: &mut Func, idx: Val) -> Val {
        f.push(0, FTy::U64, Op::CheckedIdx { idx, len: 10, msg: String::new() })
    }

    fn doubled(f: &mut Func, v: Val) -> Val {
        f.push(0, FTy::U64, Op::Bin(BinOp::Add, v, v))
    }

    fn operand(f: &Func, at: usize) -> Val {
        let mut buf = Vec::new();
        f.blocks[0].insts[at].op.uses(&mut buf);
        buf[0]
    }

    #[test]
    fn readers_take_the_index_itself() {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let first = check(&mut f, 0);
        let second = check(&mut f, first);
        doubled(&mut f, second);
        let g = run(&f).expect("two copies to spare");
        assert_eq!((operand(&g, 1), operand(&g, 2)), (0, 0));
    }

    #[test]
    fn a_write_of_the_index_ends_the_reuse() {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let d = check(&mut f, 0);
        doubled(&mut f, 0);
        f.blocks[0].insts[1].dst = Some(0);
        doubled(&mut f, d);
        assert!(run(&f).is_none());
    }
}
