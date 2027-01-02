// SPDX-License-Identifier: MPL-2.0
//! `i + k` that only feeds scaled indices is copied in front of each scaling.
//!
//! One sum shared by a load and a store (`a[i+1] = f(a[i+1])`), or computed
//! away from its scaling, keeps a register and an instruction of its own. A
//! private copy right in front of each scaling has the shape the address fold
//! takes: `[base + i*8 + k*8]`. Runs right before register allocation, ahead of
//! `idxsink`, which then moves the whole chain to its accesses.
//!
//! `FIRN_NO_IDXOFFSET=1` switches it off.

use crate::chainsink::{offset_base, scaled_index};
use crate::fir::{Func, Inst, Op, Val};
use crate::fx::HashMap;

pub fn sink(f: &Func) -> Option<Func> {
    if std::env::var_os("FIRN_NO_IDXOFFSET").is_some() || !f.secret.is_empty() || f.constant_time {
        return None;
    }
    let sums = movable_sums(f);
    if sums.is_empty() {
        return None;
    }
    let mut out = f.clone();
    for bi in 0..out.blocks.len() {
        for inst in std::mem::take(&mut out.blocks[bi].insts) {
            if inst.dst.is_some_and(|d| sums.contains_key(&d)) {
                continue;
            }
            let mut inst = inst;
            let mut copy = None;
            inst.op.for_each_use_mut(|v| {
                if let Some(sum) = sums.get(v) {
                    let nd = out.new_val_pub(sum.ty);
                    copy = Some(Inst::like(Some(nd), sum.ty, sum.op.clone(), inst.loc));
                    *v = nd;
                }
            });
            out.blocks[bi].insts.extend(copy);
            out.blocks[bi].insts.push(inst);
        }
    }
    Some(out)
}

struct Sum {
    inst: Inst,
    base: Val,
    /// readers that are scalings and may take a copy
    scalings: u32,
    /// the base was written again behind the sum
    stale: bool,
}

/// The 64-bit constant-offset sums whose readers are all scalings in their own block.
fn movable_sums(f: &Func) -> HashMap<Val, Inst> {
    let mut consts: HashMap<Val, i128> = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
            consts.insert(d, *c);
        }
    }
    let uses = crate::usecount::counts(f);
    let defs = crate::usecount::definitions(f);
    let mut sums = HashMap::default();
    for b in &f.blocks {
        let mut open: HashMap<Val, Sum> = HashMap::default();
        for i in &b.insts {
            if let Some(sum) = scaled_index(&i.op, &consts).and_then(|x| open.get_mut(&x)) {
                sum.scalings += u32::from(!sum.stale);
            }
            let Some(d) = i.dst else { continue };
            // Phis are gone here, so a loop counter has several writers: a copy
            // behind a write of its base would add to the new value.
            open.values_mut().filter(|s| s.base == d).for_each(|s| s.stale = true);
            if i.ty.bits() != 64 || defs.get(d as usize) != Some(&1) {
                continue;
            }
            if let Some(base) = offset_base(&i.op, &consts) {
                open.insert(d, Sum { inst: i.clone(), base, scalings: 0, stale: false });
            }
        }
        let all_scalings = |(d, s): &(Val, Sum)| s.scalings > 0 && uses.get(*d as usize) == Some(&s.scalings);
        sums.extend(open.into_iter().filter(all_scalings).map(|(d, s)| (d, s.inst)));
    }
    sums
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{BinOp, FTy};

    /// `sum = i + 1` read by two scalings; `rewrite` steps `i` in between.
    fn two_scalings(rewrite: bool) -> Func {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let b = f.entry();
        let i = f.param_val(0);
        let one = f.push(b, FTy::U64, Op::Const(1));
        let eight = f.push(b, FTy::U64, Op::Const(8));
        let sum = f.push(b, FTy::U64, Op::Bin(BinOp::Add, i, one));
        f.push(b, FTy::U64, Op::Bin(BinOp::Mul, sum, eight));
        if rewrite {
            let step = Inst::new(Some(i), FTy::U64, Op::Bin(BinOp::Add, i, one));
            f.blocks[b as usize].insts.push(step);
        }
        f.push(b, FTy::U64, Op::Bin(BinOp::Mul, sum, eight));
        f
    }

    #[test]
    fn a_sum_shared_by_two_scalings_is_copied_in_front_of_each() {
        let out = sink(&two_scalings(false)).expect("both readers are scalings");
        let insts = &out.blocks[0].insts;
        let adds: Vec<usize> = (0..insts.len())
            .filter(|&k| matches!(insts[k].op, Op::Bin(BinOp::Add, ..)))
            .collect();
        assert_eq!(adds.len(), 2);
        for k in adds {
            assert!(matches!(insts[k + 1].op, Op::Bin(BinOp::Mul, x, _) if Some(x) == insts[k].dst));
        }
    }

    #[test]
    fn a_sum_whose_base_is_rewritten_stays_where_it_is() {
        assert!(sink(&two_scalings(true)).is_none());
    }
}
