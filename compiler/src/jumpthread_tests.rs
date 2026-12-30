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
