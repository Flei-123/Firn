// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::fir::Term;
use crate::inline::tests::{caller_of, calls_to, calls_to_func, chain_fn};
use crate::inline::{rec_originals_take, rec_small_take};

/// The tables of the frame budget are process wide, so the tests that
/// use them take turns.
static REC_TEST_LOCK: Mutex<()> = Mutex::new(());

fn module(funcs: Vec<Func>) -> Module {
    let mut m = Module::new();
    m.funcs = funcs;
    m
}

fn size(floor: usize, loop_extra: usize, recursive_callers: bool) -> Policy {
    let budget = Budget { floor, percent: 0, loop_extra };
    Policy::Size { budget, recursive_callers }
}

/// `user` calls `callee` once before and once inside a loop.
fn caller_with_loop(callee: &str) -> Func {
    let mut f = caller_of("user", &[callee]);
    let body = f.add_block();
    let exit = f.add_block();
    // `set_term` keeps the `ret` the block already has.
    f.blocks[0].term = Term::Br(body);
    let arg = f.push(body, FTy::I32, Op::Const(1));
    let call = Op::Call { name: callee.into(), args: vec![arg] };
    let cond = f.push(body, FTy::I32, call);
    f.set_term(body, Term::BrCond { cond, then_bb: body, else_bb: exit });
    f.set_term(exit, Term::Ret(Some(cond)));
    f
}

#[test]
fn the_smallest_body_is_taken_first() {
    let mut m = module(vec![chain_fn("big", 30), chain_fn("small", 8), caller_of("user", &["big", "small"])]);
    let (n, changed) = run(&mut m, size(10, 0, false));
    assert_eq!((n, changed), (1, vec![2]));
    assert_eq!(calls_to(&m, "user", "small"), 0);
    assert_eq!(calls_to(&m, "user", "big"), 1);
}

#[test]
fn every_caller_has_its_own_budget() {
    let four = ["small"; 4];
    let mut m = module(vec![chain_fn("small", 8), caller_of("a", &four), caller_of("b", &four)]);
    assert_eq!(run(&mut m, size(16, 0, false)).0, 4);
    assert_eq!(calls_to(&m, "a", "small"), 2);
    assert_eq!(calls_to(&m, "b", "small"), 2);
}

#[test]
fn the_order_of_the_module_changes_nothing() {
    let funcs = || {
        vec![
            chain_fn("small", 8),
            caller_of("middle", &["small", "small"]),
            caller_of("top", &["middle", "small", "middle"]),
            caller_of("other", &["top", "middle"]),
        ]
    };
    let mut forward = module(funcs());
    let mut backward = module(funcs().into_iter().rev().collect());
    run(&mut forward, size(40, 0, false));
    run(&mut backward, size(40, 0, false));
    backward.funcs.reverse();
    let bodies = |m: &Module| m.funcs.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>();
    assert_eq!(bodies(&forward), bodies(&backward));
}

#[test]
fn a_requested_body_is_outside_of_the_budget() {
    let mut body = chain_fn("wanted", 30);
    body.inline_hint = Some(true);
    let mut m = module(vec![body, caller_of("user", &["wanted", "wanted"])]);
    assert_eq!(run(&mut m, size(0, 0, false)).0, 2);
}

#[test]
fn a_loop_has_an_allowance_of_its_own() {
    let mut m = module(vec![chain_fn("small", 8), caller_with_loop("small")]);
    assert_eq!(run(&mut m, size(0, 8, false)).0, 1);
    assert_eq!(calls_to(&m, "user", "small"), 1);
}

#[test]
fn hot_leaves_only_go_into_loops() {
    let mut m = module(vec![chain_fn("small", 8), caller_with_loop("small")]);
    assert_eq!(run(&mut m, Policy::HotLeaves { allowance: 8 }).0, 1);
    assert_eq!(calls_to(&m, "user", "small"), 1);
}

#[test]
fn a_callee_that_reaches_its_caller_stays_a_call() {
    let mut m = module(vec![caller_of("a", &["b"]), caller_of("b", &["a"])]);
    assert_eq!(run(&mut m, size(1000, 0, true)).0, 0);
}

#[test]
fn a_recursive_caller_keeps_its_original_for_the_frame_budget() {
    let _guard = REC_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = (rec_originals_take(), rec_small_take());
    let funcs = || vec![chain_fn("small", 8), caller_of("rec", &["small", "rec"])];
    assert_eq!(run(&mut module(funcs()), size(1000, 0, false)).0, 0);
    assert!(rec_originals_take().is_empty());
    let mut m = module(funcs());
    assert_eq!(run(&mut m, size(1000, 0, true)).0, 1);
    assert_eq!(calls_to(&m, "rec", "small"), 0);
    assert_eq!(calls_to_func(&rec_originals_take()["rec"], "small"), 1);
    assert_eq!(calls_to_func(&rec_small_take()["rec"], "small"), 0);
}
