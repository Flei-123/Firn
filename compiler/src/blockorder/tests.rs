// SPDX-License-Identifier: MPL-2.0

use super::chains::bucket;
use super::{order, thread_empty_blocks};
use crate::fir::{BlockId, CmpOp, FTy, Func, Op, Term, Val};

fn compare(f: &mut Func, block: BlockId, op: CmpOp, a: Val, limit: i128) -> Val {
    let k = f.push(block, FTy::I64, Op::Const(limit));
    f.push(block, FTy::Bool, Op::Cmp { op, ty: FTy::I64, a, b: k })
}

fn counted_loop() -> Func {
    let mut f = Func::new("counted", vec![FTy::I64], FTy::I64);
    let head = f.add_block();
    let body = f.add_block();
    let exit = f.add_block();
    let n = f.param_val(0);
    f.set_term(0, Term::Br(head));
    let c = compare(&mut f, head, CmpOp::Lt, n, 10);
    f.set_term(head, Term::BrCond { cond: c, then_bb: body, else_bb: exit });
    f.set_term(body, Term::Br(head));
    f.set_term(exit, Term::Ret(Some(n)));
    f
}

fn negative_arm() -> Func {
    let mut f = Func::new("negative", vec![FTy::I64], FTy::I64);
    let cold = f.add_block();
    let cont = f.add_block();
    let join = f.add_block();
    let x = f.param_val(0);
    let c = compare(&mut f, 0, CmpOp::Lt, x, 0);
    f.set_term(0, Term::BrCond { cond: c, then_bb: cold, else_bb: cont });
    f.set_term(cold, Term::Br(join));
    f.set_term(cont, Term::Br(join));
    f.set_term(join, Term::Ret(Some(x)));
    f
}

fn diamond() -> Func {
    let mut f = Func::new("diamond", vec![FTy::I64], FTy::I64);
    let left = f.add_block();
    let right = f.add_block();
    let join = f.add_block();
    let x = f.param_val(0);
    let c = compare(&mut f, 0, CmpOp::Lt, x, 7);
    f.set_term(0, Term::BrCond { cond: c, then_bb: left, else_bb: right });
    f.set_term(left, Term::Br(join));
    f.set_term(right, Term::Br(join));
    f.set_term(join, Term::Ret(Some(x)));
    f
}

fn scan_loop_with_sign_check() -> Func {
    let mut f = Func::new("scan", vec![FTy::I64], FTy::I64);
    let step = f.add_block();
    let test = f.add_block();
    let wrap = f.add_block();
    let done = f.add_block();
    let x = f.param_val(0);
    f.set_term(0, Term::Br(step));
    let neg = compare(&mut f, step, CmpOp::Lt, x, 0);
    f.set_term(step, Term::BrCond { cond: neg, then_bb: wrap, else_bb: test });
    f.set_term(wrap, Term::Br(test));
    let again = compare(&mut f, test, CmpOp::Gt, x, 5);
    f.set_term(test, Term::BrCond { cond: again, then_bb: step, else_bb: done });
    f.set_term(done, Term::Ret(Some(x)));
    f
}

fn assert_layout(f: &Func, expected: &[usize]) {
    assert_eq!(order(f).expect("layout"), expected, "function {}", f.name);
}

#[test]
fn entry_stays_first_and_every_block_appears_once() {
    let o = order(&counted_loop()).expect("layout");
    assert_eq!(o[0], 0);
    let mut sorted = o.clone();
    sorted.sort();
    assert_eq!(sorted, vec![0, 1, 2, 3]);
}

#[test]
fn loop_body_follows_the_head_and_the_exit_comes_last() {
    assert_layout(&counted_loop(), &[0, 1, 2, 3]);
}

#[test]
fn negative_compare_arm_goes_behind_the_join() {
    assert_layout(&negative_arm(), &[0, 2, 3, 1]);
}

#[test]
fn unknown_branch_keeps_the_then_arm_in_line() {
    assert_layout(&diamond(), &[0, 1, 3, 2]);
}

#[test]
fn scan_loop_keeps_its_head_first_and_its_sign_arm_out_of_line() {
    assert_layout(&scan_loop_with_sign_check(), &[0, 1, 2, 4, 3]);
}

#[test]
fn tiny_functions_are_left_to_the_old_layout() {
    let mut f = Func::new("tiny", vec![], FTy::Void);
    f.set_term(0, Term::Ret(None));
    assert!(order(&f).is_none());
}

#[test]
fn random_graphs_give_a_permutation_with_the_entry_first() {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = move |m: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % m as u64) as usize
    };
    for round in 0..300 {
        let n = 3 + next(14);
        let mut f = Func::new("random", vec![FTy::I64], FTy::I64);
        for _ in 1..n {
            f.add_block();
        }
        let x = f.param_val(0);
        for b in 0..n {
            let t = next(n) as BlockId;
            let e = next(n) as BlockId;
            match next(5) {
                0 => f.set_term(b as BlockId, Term::Ret(Some(x))),
                1 | 2 => f.set_term(b as BlockId, Term::Br(t)),
                3 => {
                    let c = compare(&mut f, b as BlockId, CmpOp::Lt, x, next(3) as i128 - 1);
                    f.set_term(b as BlockId, Term::BrCond { cond: c, then_bb: t, else_bb: e });
                }
                _ => f.set_term(
                    b as BlockId,
                    Term::Switch { val: x, ty: FTy::I64, cases: vec![(1, t), (2, e)], default: t },
                ),
            }
        }
        let o = order(&f).unwrap_or_else(|| panic!("round {round}: no layout"));
        assert_eq!(o[0], 0);
        let mut sorted = o.clone();
        sorted.sort();
        assert_eq!(sorted, (0..n).collect::<Vec<_>>(), "round {round}");
    }
}

fn equality_arm(op: CmpOp) -> Func {
    let mut f = Func::new("equality", vec![FTy::I64], FTy::I64);
    let arm = f.add_block();
    let join = f.add_block();
    let x = f.param_val(0);
    let c = compare(&mut f, 0, op, x, 65);
    f.set_term(0, Term::BrCond { cond: c, then_bb: arm, else_bb: join });
    f.set_term(arm, Term::Br(join));
    f.set_term(join, Term::Ret(Some(x)));
    f
}

#[test]
fn equal_arm_goes_behind_the_join() {
    assert_layout(&equality_arm(CmpOp::Eq), &[0, 2, 1]);
}

#[test]
fn not_equal_arm_stays_in_line() {
    assert_layout(&equality_arm(CmpOp::Ne), &[0, 1, 2]);
}

fn forwarding_chain() -> Func {
    let mut f = Func::new("chain", vec![FTy::I64], FTy::I64);
    let arm = f.add_block();
    let first = f.add_block();
    let second = f.add_block();
    let join = f.add_block();
    let x = f.param_val(0);
    let c = compare(&mut f, 0, CmpOp::Lt, x, 7);
    f.set_term(0, Term::BrCond { cond: c, then_bb: arm, else_bb: first });
    f.push(arm, FTy::I64, Op::Const(5));
    f.set_term(arm, Term::Br(second));
    f.set_term(first, Term::Br(second));
    f.set_term(second, Term::Br(join));
    f.set_term(join, Term::Ret(Some(x)));
    f
}

fn never_nothing(_: &crate::fir::Inst) -> bool {
    false
}

#[test]
fn empty_blocks_are_skipped_and_marked_dead() {
    let t = thread_empty_blocks(&forwarding_chain(), &never_nothing).expect("threaded");
    let targets: Vec<_> = t.func.blocks.iter().map(|b| b.term.successors()).collect();
    assert_eq!(targets[0], vec![1, 4]);
    assert_eq!(targets[1], vec![4]);
    assert_eq!(t.dead, vec![false, false, true, true, false]);
}

#[test]
fn blocks_with_code_are_never_skipped() {
    let mut f = forwarding_chain();
    f.push(3, FTy::I64, Op::Const(9));
    let t = thread_empty_blocks(&f, &never_nothing).expect("threaded");
    assert_eq!(t.func.blocks[0].term.successors(), vec![1, 3]);
    assert_eq!(t.func.blocks[1].term.successors(), vec![3]);
    assert_eq!(t.dead, vec![false, false, true, false, false]);
}

#[test]
fn blocks_whose_code_vanishes_are_skipped_too() {
    let mut f = forwarding_chain();
    f.push(3, FTy::I64, Op::Const(9));
    let t = thread_empty_blocks(&f, &|i| matches!(i.op, Op::Const(9))).expect("threaded");
    assert_eq!(t.func.blocks[1].term.successors(), vec![4]);
}

#[test]
fn a_ring_of_empty_blocks_is_left_alone() {
    let mut f = Func::new("ring", vec![FTy::I64], FTy::I64);
    let a = f.add_block();
    let b = f.add_block();
    let x = f.param_val(0);
    f.set_term(0, Term::Br(a));
    f.set_term(a, Term::Br(b));
    f.set_term(b, Term::Br(a));
    let _ = x;
    assert!(thread_empty_blocks(&f, &never_nothing).is_none());
}

#[test]
fn switch_targets_are_threaded() {
    let mut f = Func::new("switch", vec![FTy::I64], FTy::I64);
    let hop = f.add_block();
    let land = f.add_block();
    let x = f.param_val(0);
    f.set_term(0, Term::Switch { val: x, ty: FTy::I64, cases: vec![(1, hop), (2, land)], default: hop });
    f.set_term(hop, Term::Br(land));
    f.set_term(land, Term::Ret(Some(x)));
    let t = thread_empty_blocks(&f, &never_nothing).expect("threaded");
    assert_eq!(t.func.blocks[0].term.successors(), vec![2, 2, 2]);
}

#[test]
fn buckets_follow_the_rounded_quarter_octave() {
    let mut x = 1e-20f64;
    while x < 1e12 {
        assert_eq!(bucket(x), (x.log2() * 4.0).round() as i32, "x = {x}");
        x *= 1.0173;
    }
    assert_eq!(bucket(1.0), 0);
    assert_eq!(bucket(0.5), -4);
    assert_eq!(bucket(0.0), i32::MIN);
    assert_eq!(bucket(f64::NAN), i32::MIN);
}
