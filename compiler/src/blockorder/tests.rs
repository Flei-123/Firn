// SPDX-License-Identifier: MPL-2.0

use super::order;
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
    let c = compare(&mut f, 0, CmpOp::Eq, x, 7);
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
