// SPDX-License-Identifier: MPL-2.0
//! `a[i] += b[i]`: the load of `a[i]` moves behind the load of `b[i]`.
//!
//! The source reads `a[i]` first, so the load that belongs to the store is not next to it, and x86
//! needs four instructions. With the two loads swapped the code generator (`regalloc/load_op.rs`)
//! sees load, operation and store of one address in a row and emits `add [mem], reg`.
//!
//! A load only passes instructions that neither write memory nor stop the program.
//! `FIRN_NO_LOADSINK=1` switches it off.

use crate::fir::{BinOp, Block, FTy, Func, Op, Term, Val};

/// How far a load may move: farther away its value would hold its register for long anyway.
const MAX_DISTANCE: usize = 16;

pub(crate) fn run(f: &mut Func) -> usize {
    if std::env::var_os("FIRN_NO_LOADSINK").is_some() || f.constant_time || !f.secret.is_empty() {
        return 0;
    }
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for store in 2..b.insts.len() {
            if let Some(load) = separated_load(b, store) {
                moves.push((bi, load, store - 1));
            }
        }
    }
    moves.retain(|&(bi, load, _)| f.blocks[bi].insts[load].dst.is_some_and(|v| read_once(f, v)));
    // The ranges do not overlap: each ends in front of a store, and none contains one.
    for &(bi, load, operation) in &moves {
        f.blocks[bi].insts[load..operation].rotate_left(1);
    }
    moves.len()
}

/// The place of the load for `*addr = *addr op other` with its store at `store`, if it stands apart.
fn separated_load(b: &Block, store: usize) -> Option<usize> {
    let Op::Store { addr, val } = b.insts[store].op else { return None };
    let operation = &b.insts[store - 1];
    let Op::Bin(op, x, y) = operation.op else { return None };
    let foldable = matches!(op, BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor);
    if operation.dst != Some(val) || !foldable || !matches!(operation.ty, FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64) {
        return None;
    }
    for at in (store.saturating_sub(MAX_DISTANCE)..store - 1).rev() {
        let i = &b.insts[at];
        let first_operand = i.dst == Some(x) || (op != BinOp::Sub && i.dst == Some(y));
        if first_operand && matches!(i.op, Op::Load { addr: a } if a == addr) {
            return (at + 1 < store - 1).then_some(at);
        }
        if !may_be_passed(&i.op) {
            return None;
        }
    }
    None
}

fn may_be_passed(op: &Op) -> bool {
    match op {
        Op::Bin(op, ..) => !matches!(op, BinOp::Div | BinOp::Rem),
        Op::Const(_) | Op::Cmp { .. } | Op::Cast { .. } | Op::PtrAdd { .. } | Op::Load { .. } => true,
        _ => false,
    }
}

fn read_once(f: &Func, v: Val) -> bool {
    let mut reads = Vec::new();
    let mut count = 0;
    for b in &f.blocks {
        reads.clear();
        b.insts.iter().for_each(|i| i.op.uses(&mut reads));
        if let Term::Ret(Some(x)) | Term::BrCond { cond: x, .. } | Term::Switch { val: x, .. } = &b.term {
            reads.push(*x);
        }
        count += reads.iter().filter(|x| **x == v).count();
    }
    count == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `t = *p; u = *q; [*q = u;] *p = t op u`
    fn update(op: BinOp, swapped: bool, write_between: bool) -> Func {
        let mut f = Func::new("t", vec![FTy::Ptr, FTy::Ptr], FTy::Void);
        let t = f.push(0, FTy::U64, Op::Load { addr: 0 });
        let u = f.push(0, FTy::U64, Op::Load { addr: 1 });
        if write_between {
            f.push_void(0, FTy::U64, Op::Store { addr: 1, val: u });
        }
        let (x, y) = if swapped { (u, t) } else { (t, u) };
        let sum = f.push(0, FTy::U64, Op::Bin(op, x, y));
        f.push_void(0, FTy::U64, Op::Store { addr: 0, val: sum });
        f.set_term(0, Term::Ret(None));
        f
    }

    fn first_address(f: &Func) -> Val {
        let Op::Load { addr } = f.blocks[0].insts[0].op else { panic!("no load") };
        addr
    }

    #[test]
    fn the_load_moves_next_to_its_operation() {
        for swapped in [false, true] {
            let mut f = update(BinOp::Add, swapped, false);
            assert_eq!((run(&mut f), first_address(&f)), (1, 1));
            assert_eq!(run(&mut f), 0);
        }
    }

    #[test]
    fn no_load_passes_a_write() {
        assert_eq!(run(&mut update(BinOp::Add, false, true)), 0);
    }

    #[test]
    fn the_second_operand_of_a_difference_is_no_target() {
        assert_eq!(run(&mut update(BinOp::Sub, true, false)), 0);
        assert_eq!(run(&mut update(BinOp::Sub, false, false)), 1);
    }
}
