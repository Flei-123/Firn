// SPDX-License-Identifier: MPL-2.0
//! Two phis of one block with the same incoming values are one value.
//!
//! `mem2reg` makes one phi per variable. `k = a[0]` in a loop condition and the copy of `k` the
//! body starts with become twins, and each of them holds a register across the whole loop.

use crate::fir::{Inst, Op, Val};
use crate::fx::HashMap;

/// `phis` are the leading phis of a block, their entry lists already sorted by predecessor.
/// Enters every twin into `map` with the first phi that says the same.
pub(crate) fn find(phis: &[Inst], map: &mut HashMap<Val, Val>) {
    for (at, i) in phis.iter().enumerate().skip(1) {
        let (Some(d), Op::Phi { incoming }) = (i.dst, &i.op) else { continue };
        if map.contains_key(&d) {
            continue;
        }
        let twin = phis[..at].iter().find(|p| {
            p.ty == i.ty && matches!(&p.op, Op::Phi { incoming: other } if other == incoming)
        });
        if let Some(first) = twin.and_then(|p| p.dst) {
            map.insert(d, first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{FTy, Func, Term};

    /// Block 1 loops on itself; its two phis carry the values `x` and `y` around.
    fn two_phis() -> (Func, Val, Val) {
        let mut f = Func::new("t", vec![FTy::U64, FTy::Bool, FTy::U64], FTy::U64);
        let (head, end) = (f.add_block(), f.add_block());
        f.set_term(0, Term::Br(head));
        let x = f.push(head, FTy::U64, Op::Phi { incoming: vec![(0, 0), (1, 2)] });
        let y = f.push(head, FTy::U64, Op::Phi { incoming: vec![(0, 2), (1, 0)] });
        let z = f.push(head, FTy::U64, Op::Phi { incoming: vec![(0, 0), (1, 2)] });
        f.set_term(head, Term::BrCond { cond: 1, then_bb: head, else_bb: end });
        let sum = f.push(end, FTy::U64, Op::Bin(crate::fir::BinOp::Add, y, z));
        f.set_term(end, Term::Ret(Some(sum)));
        (f, x, z)
    }

    #[test]
    fn only_the_twin_is_replaced() {
        let (f, x, z) = two_phis();
        let mut map = HashMap::default();
        find(&f.blocks[1].insts, &mut map);
        assert_eq!(map.into_iter().collect::<Vec<_>>(), vec![(z, x)]);
    }

    #[test]
    fn simplify_phis_leaves_one_of_the_twins() {
        let (mut f, x, z) = two_phis();
        assert!(crate::mem2reg::simplify_phis(&mut f) > 0);
        let Op::Bin(_, _, right) = f.blocks[2].insts[0].op else { panic!("the sum is gone") };
        assert_eq!((right, right != z), (x, true));
    }
}
