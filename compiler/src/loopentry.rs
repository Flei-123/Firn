// SPDX-License-Identifier: MPL-2.0
//! A loop whose first test cannot fail is entered at its body.
//!
//! `if 0 < n { i = 0; while i < n { .. } }` (or `while i < 10`) asks on the way in what is already
//! known. The jump into the loop goes to the body, and the head becomes the test at the bottom.
//!
//! The question is answered on SSA, where the phis say what an edge brings, and the jump is moved
//! after phi elimination, where the phi copies already stand in front of it. Moving it is right
//! because the head holds nothing but the comparison: it writes no value anybody else reads.
//! x86-64 only. `FIRN_NO_LOOPENTRY=1` switches it off.

use crate::fir::{Block, BlockId, Func, Op, Term, Val};
use crate::fx::HashMap;

/// The block in front of a loop, the head, and what the first test yields.
pub(crate) struct Entry {
    from: usize,
    head: usize,
    cond: Val,
    outcome: bool,
}

/// The condition of a block that consists of phis and the comparison its branch reads.
fn test_only(b: &Block) -> Option<Val> {
    let Term::BrCond { cond, .. } = b.term else { return None };
    match &b.insts[b.phi_count()..] {
        [i] if i.dst == Some(cond) && matches!(i.op, Op::Cmp { .. }) => Some(cond),
        _ => None,
    }
}

/// Drops every entry whose comparison has a reader besides the branch of its head.
fn keep_private_tests(f: &Func, entries: &mut Vec<Entry>) {
    let mut read = Vec::new();
    for b in f.blocks.iter() {
        read.clear();
        b.insts.iter().for_each(|i| i.op.uses(&mut read));
        match b.term {
            Term::BrCond { cond, .. } => read.push(cond),
            Term::Switch { val, .. } => read.push(val),
            Term::Ret(Some(v)) => read.push(v),
            _ => {}
        }
        entries.retain(|e| {
            let own_branch = usize::from(b.id as usize == e.head);
            read.iter().filter(|v| **v == e.cond).count() == own_branch
        });
    }
}

fn brought_by(f: &Func, from: usize, head: usize, v: Val) -> Val {
    for i in &f.blocks[head].insts {
        if let (Some(d), Op::Phi { incoming }) = (i.dst, &i.op) {
            if d == v {
                return incoming.iter().find(|(p, _)| *p as usize == from).map_or(v, |(_, x)| *x);
            }
        }
    }
    v
}

fn target(b: &Block, outcome: bool) -> Option<BlockId> {
    match b.term {
        Term::BrCond { then_bb, else_bb, .. } => Some(if outcome { then_bb } else { else_bb }),
        _ => None,
    }
}

/// `(from, head, condition)` of every head with one way in and one way back.
fn candidates(f: &Func, preds: &[Vec<usize>]) -> Vec<(usize, usize, Val)> {
    let mut out = Vec::new();
    for (head, b) in f.blocks.iter().enumerate() {
        let (Some(cond), [p, q]) = (test_only(b), &preds[head][..]) else { continue };
        for from in [*p, *q] {
            if matches!(f.blocks[from].term, Term::Br(_)) {
                out.push((from, head, cond));
            }
        }
    }
    out
}

pub(crate) fn decided_entries(f: &Func) -> Vec<Entry> {
    let numbered = f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i);
    let applies = crate::target::active() == crate::target::Target::X86_64 && numbered;
    if !applies || f.constant_time || !f.secret.is_empty() || std::env::var_os("FIRN_NO_LOOPENTRY").is_some() {
        return Vec::new();
    }
    let preds = crate::mem2reg::preds(f);
    let found = candidates(f, &preds);
    if found.is_empty() {
        return Vec::new();
    }
    let consts = crate::opt::const_map(f);
    let comparisons = crate::cmpfacts::Comparisons::of(f);
    let mut decided: Vec<Entry> = Vec::new();
    for (from, head, cond) in found {
        let on_edge = |v: Val| brought_by(f, from, head, v);
        let outcome = constant_outcome(f, head, &consts, &on_edge)
            .or_else(|| comparisons.decided_with(cond, &crate::opt::facts_at(f, &preds, from), &on_edge));
        if let Some(outcome) = outcome {
            decided.push(Entry { from, head, cond, outcome });
        }
    }
    keep_loop_entries(f, &preds, decided)
}

/// The other way into the head has to come out of the body, or the loop would get two entries.
fn keep_loop_entries(f: &Func, preds: &[Vec<usize>], mut entries: Vec<Entry>) -> Vec<Entry> {
    if entries.is_empty() {
        return entries;
    }
    keep_private_tests(f, &mut entries);
    let dom = crate::mem2reg::dominators(f);
    entries.retain(|e| {
        let latch = preds[e.head].iter().copied().find(|p| *p != e.from);
        let body = target(&f.blocks[e.head], e.outcome).map(|t| t as usize);
        matches!((latch, body), (Some(l), Some(b)) if dom.has(l, e.head) && dom.has(l, b) && !dom.has(e.from, e.head))
    });
    entries
}

fn constant_outcome(
    f: &Func,
    head: usize,
    consts: &HashMap<Val, i128>,
    on_edge: &dyn Fn(Val) -> Val,
) -> Option<bool> {
    let Op::Cmp { op, ty, a, b } = &f.blocks[head].insts.last()?.op else { return None };
    let (x, y) = (consts.get(&on_edge(*a))?, consts.get(&on_edge(*b))?);
    (!ty.is_float()).then(|| crate::opt::fold_cmp(*ty, *op, *x, *y) != 0)
}

/// Phi elimination may have put copies into a head; such a loop keeps its first test.
pub(crate) fn skip_first_test(f: &mut Func, entries: &[Entry]) {
    for e in entries {
        let unchanged = matches!(f.blocks[e.from].term, Term::Br(t) if t as usize == e.head);
        if !unchanged || test_only(&f.blocks[e.head]).is_none() {
            continue;
        }
        if let Some(body) = target(&f.blocks[e.head], e.outcome) {
            f.blocks[e.from].term = Term::Br(body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{BinOp, CmpOp, FTy};

    /// `for i = start; i < bound; i += 1 {}` behind `if start < bound`, when `guarded`.
    fn counted(guarded: bool, bound: Option<i128>) -> Func {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let (front, head, body, end) = (f.add_block(), f.add_block(), f.add_block(), f.add_block());
        let start = f.push(0, FTy::U64, Op::Const(0));
        let limit = bound.map_or(0, |k| f.push(0, FTy::U64, Op::Const(k)));
        if guarded {
            let cond = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: start, b: limit });
            f.set_term(0, Term::BrCond { cond, then_bb: front, else_bb: end });
        } else {
            f.set_term(0, Term::Br(front));
        }
        f.set_term(front, Term::Br(head));
        let i = f.push(head, FTy::U64, Op::Phi { incoming: vec![(front, start)] });
        let cond = f.push(head, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: i, b: limit });
        f.set_term(head, Term::BrCond { cond, then_bb: body, else_bb: end });
        let one = f.push(body, FTy::U64, Op::Const(1));
        let next = f.push(body, FTy::U64, Op::Bin(BinOp::Add, i, one));
        f.set_term(body, Term::Br(head));
        if let Op::Phi { incoming } = &mut f.blocks[head as usize].insts[0].op {
            incoming.push((body, next));
        }
        f.set_term(end, Term::Ret(None));
        f
    }

    fn entry_target(mut f: Func) -> BlockId {
        crate::phi::eliminate_func(&mut f).expect("phi elimination");
        f.blocks[1].term.successors()[0]
    }

    #[test]
    fn a_guard_in_front_decides_the_first_test() {
        assert_eq!(entry_target(counted(true, None)), 3);
    }

    #[test]
    fn constant_bounds_decide_the_first_test() {
        assert_eq!(entry_target(counted(false, Some(4))), 3);
    }

    #[test]
    fn an_unknown_or_empty_range_keeps_the_first_test() {
        assert_eq!(entry_target(counted(false, None)), 2);
        assert_eq!(entry_target(counted(false, Some(0))), 2);
    }
}
