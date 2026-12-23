// SPDX-License-Identifier: MPL-2.0
//! What a branch on a comparison with a CONSTANT proves about the other operand.
//!
//! The range analysis reads the far side of a fact (`n` in `i < n`) by its structure alone,
//! because asking the facts about it again could go around in circles. A fact against a constant
//! has no far side to ask about, so it always counts: `if n < 1000 { while i < n { .. } }`
//! bounds `i` by 998.

use crate::fir::{CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::HashMap;
use crate::rangecheck::{invert, reinterpret, ty_range, Range};

/// Per value: the block a bound starts to hold in (and in everything that block dominates).
pub(crate) type Bounds = HashMap<Val, Vec<(usize, Range)>>;

fn values_with(op: CmpOp, k: i128, full: Range) -> Option<Range> {
    Some(match op {
        CmpOp::Lt => (full.0, k - 1),
        CmpOp::Le => (full.0, k),
        CmpOp::Gt => (k + 1, full.1),
        CmpOp::Ge => (k, full.1),
        CmpOp::Eq => (k, k),
        CmpOp::Ne => return None,
    })
}

pub(crate) fn collect(f: &Func, preds: &[Vec<usize>], cmps: &HashMap<Val, (CmpOp, FTy, Val, Val)>) -> Bounds {
    let mut out = Bounds::default();
    let consts = crate::opt::const_map(f);
    for (p, b) in f.blocks.iter().enumerate() {
        let Term::BrCond { cond, then_bb, else_bb } = b.term else { continue };
        let Some(&(op, ty, x, y)) = cmps.get(&cond) else { continue };
        let (op, v, k) = match (consts.get(&x), consts.get(&y)) {
            (None, Some(k)) => (op, x, *k),
            (Some(k), None) => (op.mirrored(), y, *k),
            _ => continue,
        };
        let Some(full) = ty_range(ty).filter(|r| then_bb != else_bb && (r.0..=r.1).contains(&k)) else { continue };
        for (to, op) in [(then_bb as usize, op), (else_bb as usize, invert(op))] {
            // With a second way in, being there does not mean the branch went that way.
            if to == p || preds[to].len() != 1 {
                continue;
            }
            if let Some(r) = values_with(op, k, full).and_then(|r| reinterpret(r, ty, f.val_ty(v))) {
                out.entry(v).or_default().push((to, r));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_arms_get_their_side_of_the_constant() {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let (low, high) = (f.add_block(), f.add_block());
        let k = f.push(0, FTy::U64, Op::Const(100));
        let cond = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Gt, ty: FTy::U64, a: k, b: 0 });
        f.set_term(0, Term::BrCond { cond, then_bb: low, else_bb: high });
        f.set_term(low, Term::Ret(None));
        f.set_term(high, Term::Ret(None));
        let cmps = [(cond, (CmpOp::Gt, FTy::U64, k, 0))].into_iter().collect();
        let bounds = collect(&f, &crate::mem2reg::preds(&f), &cmps);
        assert_eq!(bounds[&0], vec![(1, (0, 99)), (2, (100, u64::MAX as i128))]);
    }
}
