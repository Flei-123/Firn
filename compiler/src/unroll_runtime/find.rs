// SPDX-License-Identifier: MPL-2.0
//! Recognises a small counted loop, tested at the top or at the bottom, whose
//! limit is only known at run time.

use crate::fir::{BinOp, CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::HashSet;

/// Copies of the body per pass through the unrolled loop.
pub(super) const FACTOR: usize = 4;
/// Bigger bodies gain too little per saved branch to pay for four copies.
const MAX_BODY: usize = 16;

pub(super) struct Loop {
    /// the one block that enters the loop
    pub pre: usize,
    /// holds the phis and the exit test
    pub head: usize,
    /// the work of one pass; the same block as `head` in a bottom-tested loop
    pub body: usize,
    pub exit: usize,
    /// the counter's phi
    pub iv: Val,
    /// the counter's value after one pass
    pub next: Val,
    pub limit: Val,
    pub ty: FTy,
}

impl Loop {
    pub fn bottom_tested(&self) -> bool {
        self.head == self.body
    }
}

pub(super) fn find(f: &Func, done: &HashSet<usize>) -> Option<Loop> {
    (0..f.blocks.len()).filter(|b| !done.contains(b)).find_map(|b| loop_at(f, b))
}

/// `head: phis, c = iv < limit, brcond c body exit; body: ..., br head`, or
/// the same in one block which tests the counter after its step.
fn loop_at(f: &Func, head: usize) -> Option<Loop> {
    let (cond, body, exit) = match f.blocks[head].term {
        Term::BrCond { cond, then_bb, else_bb } if then_bb != else_bb => (cond, then_bb as usize, else_bb as usize),
        _ => return None,
    };
    if exit == head || (body != head && !(is_latch_of(f, body, head) && only_tests(f, head, body, cond))) {
        return None;
    }
    let pre = only_entry(f, head, body)?;
    if !body_is_copyable(f, body) {
        return None;
    }
    let (ty, tested, limit) = match def_in(f, head, cond)? {
        Op::Cmp { op: CmpOp::Lt, ty, a, b } => (*ty, *a, *b),
        _ => return None,
    };
    if ty.is_float() || ty.is_vector() || matches!(ty, FTy::Ptr | FTy::Bool) {
        return None;
    }
    if def_in(f, head, limit).is_some() || def_in(f, body, limit).is_some() {
        return None;
    }
    let iv = counter(f, head, body, tested)?;
    let next = back_value(f, head, body, iv)?;
    if !steps_by_one(f, body, iv, next) {
        return None;
    }
    let found = Loop { pre, head, body, exit, iv, next, limit, ty };
    super::profit::runs_long_enough(f, &found).then_some(found)
}

/// Wider steps are left alone: they gained nothing when measured, and their
/// counter could pass the type's end inside the unrolled loop.
fn steps_by_one(f: &Func, body: usize, iv: Val, next: Val) -> bool {
    let (x, y) = match def_in(f, body, next) {
        Some(Op::Bin(BinOp::Add, x, y)) => (*x, *y),
        Some(Op::CheckedBin { op: BinOp::Add, a, b, .. }) => (*a, *b),
        _ => return false,
    };
    (x == iv && const_of(f, y) == Some(1)) || (y == iv && const_of(f, x) == Some(1))
}

fn is_latch_of(f: &Func, body: usize, head: usize) -> bool {
    matches!(f.blocks[body].term, Term::Br(t) if t as usize == head)
        && !f.blocks[body].has_phi()
        && f.blocks.iter().enumerate().all(|(i, b)| i == head || !b.term.successors().contains(&(body as u32)))
}

/// The head is not copied, so the body may read nothing it computes but phis.
fn only_tests(f: &Func, head: usize, body: usize, cond: Val) -> bool {
    let head_is_bare = f.blocks[head].insts.iter().all(|i| matches!(i.op, Op::Phi { .. }) || i.dst == Some(cond));
    let mut uses = Vec::new();
    f.blocks[body].insts.iter().for_each(|i| i.op.uses(&mut uses));
    head_is_bare && !uses.contains(&cond)
}

/// A bottom-tested loop compares the stepped counter, a top-tested one the phi.
fn counter(f: &Func, head: usize, body: usize, tested: Val) -> Option<Val> {
    if head != body {
        return back_value(f, head, body, tested).map(|_| tested);
    }
    f.blocks[head].insts.iter().filter_map(|i| i.dst).find(|&p| back_value(f, head, body, p) == Some(tested))
}

/// What the phi `phi` of `head` receives over the back edge from `body`.
fn back_value(f: &Func, head: usize, body: usize, phi: Val) -> Option<Val> {
    match def_in(f, head, phi)? {
        Op::Phi { incoming } => incoming.iter().find(|(q, _)| *q as usize == body).map(|&(_, v)| v),
        _ => None,
    }
}

fn only_entry(f: &Func, head: usize, body: usize) -> Option<usize> {
    let mut entry = None;
    for (i, b) in f.blocks.iter().enumerate() {
        if i == body || !b.term.successors().iter().any(|&s| s as usize == head) {
            continue;
        }
        if entry.replace(i).is_some() {
            return None;
        }
    }
    entry
}

/// Calls dwarf the loop overhead; vector loops are already unrolled by the
/// vectorizer; `asm` labels and stack slots must not be duplicated.
fn body_is_copyable(f: &Func, body: usize) -> bool {
    let mut size = 0;
    for i in &f.blocks[body].insts {
        match i.op {
            Op::Phi { .. } => continue,
            Op::Call { .. }
            | Op::CallIndirect { .. }
            | Op::Syscall { .. }
            | Op::Asm { .. }
            | Op::ThreadSpawn { .. }
            | Op::Alloca { .. } => return false,
            _ if i.ty.is_vector() => return false,
            _ => size += 1,
        }
    }
    size <= MAX_BODY
}

fn def_in(f: &Func, block: usize, v: Val) -> Option<&Op> {
    f.blocks[block].insts.iter().find(|i| i.dst == Some(v)).map(|i| &i.op)
}

fn const_of(f: &Func, v: Val) -> Option<i128> {
    f.blocks.iter().flat_map(|b| &b.insts).find(|i| i.dst == Some(v)).and_then(|i| match i.op {
        Op::Const(c) => Some(c),
        _ => None,
    })
}
