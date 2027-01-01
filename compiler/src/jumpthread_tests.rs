// SPDX-License-Identifier: MPL-2.0
use super::*;

/// `entry: brcond %p, a, b; a, b -> join: flag = phi [a true, b false]; brcond flag, t, e`,
/// with the value `x = phi [a 1, b 2]` read behind the join.
fn flag_join() -> (Func, [BlockId; 6]) {
    let mut f = Func::new("f", vec![FTy::Bool], FTy::U64);
    let p = f.param_val(0);
    let (a, b, j, t, e) = (f.add_block(), f.add_block(), f.add_block(), f.add_block(), f.add_block());
    f.set_term(0, Term::BrCond { cond: p, then_bb: a, else_bb: b });
    let yes = f.push(a, FTy::Bool, Op::Const(1));
    let one = f.push(a, FTy::U64, Op::Const(1));
    f.set_term(a, Term::Br(j));
    let no = f.push(b, FTy::Bool, Op::Const(0));
    let two = f.push(b, FTy::U64, Op::Const(2));
    f.set_term(b, Term::Br(j));
    let flag = f.push(j, FTy::Bool, Op::Phi { incoming: vec![(a, yes), (b, no)] });
    let x = f.push(j, FTy::U64, Op::Phi { incoming: vec![(a, one), (b, two)] });
    f.set_term(j, Term::BrCond { cond: flag, then_bb: t, else_bb: e });
    f.set_term(t, Term::Ret(Some(x)));
    f.set_term(e, Term::Ret(Some(x)));
    (f, [0, a, b, j, t, e])
}

#[test]
fn edges_with_a_known_flag_skip_the_join() {
    let (mut f, [_, a, b, j, ..]) = flag_join();
    assert_eq!(run(&mut f), 2);
    for pred in [a, b] {
        assert!(!f.blocks[pred as usize].term.successors().contains(&j));
    }
    f.verify_phis().expect("phis stay consistent");
    assert_eq!(run(&mut f), 0, "nothing is left to thread");
}

#[test]
fn a_constant_time_function_keeps_its_jumps() {
    let (mut f, _) = flag_join();
    f.constant_time = true;
    assert_eq!(run(&mut f), 0);
}

#[test]
fn a_loop_header_stays_even_beside_dead_blocks() {
    let (mut f, [_, _, _, j, t, _]) = flag_join();
    // `t -> latch -> j` closes a loop; the dead block also jumps into it
    let latch = f.add_block();
    let dead = f.add_block();
    f.blocks[t as usize].term = Term::Br(latch);
    f.set_term(latch, Term::Br(j));
    f.set_term(dead, Term::Br(latch));
    let again = f.push(latch, FTy::Bool, Op::Const(1));
    for inst in &mut f.blocks[j as usize].insts {
        let dst = inst.dst.unwrap_or_default();
        let value = if inst.ty == FTy::Bool { again } else { dst };
        if let Op::Phi { incoming } = &mut inst.op {
            incoming.push((latch, value));
        }
    }
    assert_eq!(run(&mut f), 0);
}

/// `entry: brcond %p, rhs, join; rhs -> join; join: c = phi [entry p, rhs q]; brcond c, t, e`,
/// the shape `p && q` lowers to. `arms` picks where the entry branches to.
fn short_circuit(arms: impl Fn(BlockId, BlockId) -> (BlockId, BlockId)) -> (Func, [BlockId; 4]) {
    let mut f = Func::new("f", vec![FTy::Bool, FTy::Bool], FTy::U64);
    let (p, q) = (f.param_val(0), f.param_val(1));
    let (rhs, j, t, e) = (f.add_block(), f.add_block(), f.add_block(), f.add_block());
    let (then_bb, else_bb) = arms(rhs, j);
    f.set_term(0, Term::BrCond { cond: p, then_bb, else_bb });
    f.set_term(rhs, Term::Br(j));
    let c = f.push(j, FTy::Bool, Op::Phi { incoming: vec![(0, p), (rhs, q)] });
    f.set_term(j, Term::BrCond { cond: c, then_bb: t, else_bb: e });
    let one = f.push(t, FTy::U64, Op::Const(1));
    f.set_term(t, Term::Ret(Some(one)));
    let two = f.push(e, FTy::U64, Op::Const(2));
    f.set_term(e, Term::Ret(Some(two)));
    (f, [rhs, j, t, e])
}

#[test]
fn an_edge_that_tested_the_flag_takes_the_matching_arm() {
    for (is_and, mut case) in [(true, short_circuit(|rhs, j| (rhs, j))), (false, short_circuit(|rhs, j| (j, rhs)))] {
        let (f, [_, j, t, e]) = &mut case;
        assert_eq!(run(f), 1);
        let want = if is_and { *e } else { *t };
        let direct = f.blocks[0].term.successors().into_iter().find(|s| *s != 1 && *s != *j);
        let next = direct.filter(|s| *s > *e).expect("the entry leaves through a new block");
        assert_eq!(f.blocks[next as usize].term.successors(), vec![want]);
        f.verify_phis().expect("phis stay consistent");
    }
}

#[test]
fn an_edge_that_tested_something_else_stays() {
    let (mut f, [rhs, ..]) = short_circuit(|rhs, j| (rhs, j));
    let q = f.param_val(1);
    f.blocks[0].term = Term::BrCond { cond: q, then_bb: rhs, else_bb: 2 };
    assert_eq!(run(&mut f), 0);
}

#[test]
fn a_branch_with_both_arms_to_the_join_says_nothing() {
    let (mut f, _) = short_circuit(|_, j| (j, j));
    assert_eq!(run(&mut f), 0);
}
