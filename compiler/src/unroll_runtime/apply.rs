// SPDX-License-Identifier: MPL-2.0
//! Builds the unrolled loop in front of the original one, which stays as the
//! remainder loop:
//!
//! ```text
//! pre   -> guard:  limit >= reach ?            -> entry : head
//!          entry:  init < limit - reach ?      -> wide  : head
//!          wide:   FACTOR copies; next < limit - reach ? wide : out
//! ```
//!
//! `reach` is `FACTOR - 1`: below `limit - reach` all copies are
//! known to run, so no test is needed between them. Every check of the body is
//! copied along and fires in the same order as before.
//!
//! A top-tested loop leaves through its head only, so `out` is that head. A
//! bottom-tested loop must not run its body again once the counter reached the
//! limit: `out` is a `tail` with that test, and both exits meet in `join`.

use crate::fir::{BinOp, BlockId, CmpOp, FTy, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

use super::find::{Loop, FACTOR};

struct Phi {
    dst: Val,
    init: Val,
    back: Val,
}

struct New {
    guard: usize,
    entry: usize,
    wide: usize,
    /// `tail` and `join` exist for bottom-tested loops only
    tail: Option<usize>,
    join: usize,
}

/// Returns the block of the new unrolled loop.
pub(super) fn apply(f: &mut Func, l: &Loop) -> usize {
    let phis = loop_phis(f, l);
    let mut new = New {
        guard: f.add_block() as usize,
        entry: f.add_block() as usize,
        wide: f.add_block() as usize,
        tail: None,
        join: l.exit,
    };
    if l.bottom_tested() {
        new.tail = Some(f.add_block() as usize);
        new.join = f.add_block() as usize;
    }
    let short_limit = build_guard(f, l, &new);
    build_entry(f, l, &new, &phis, short_limit);
    let copies = build_wide(f, l, &new, &phis, short_limit);
    if let Some(tail) = new.tail {
        build_tail(f, l, tail, new.join, &copies);
        reroute_outside(f, l, &new, tail, &copies);
    }
    rewire_loop(f, l, &new, &phis, &copies);
    new.wide
}

fn loop_phis(f: &Func, l: &Loop) -> Vec<Phi> {
    f.blocks[l.head]
        .insts
        .iter()
        .filter_map(|i| match &i.op {
            Op::Phi { incoming } => {
                let from = |p: usize| incoming.iter().find(|(q, _)| *q as usize == p).map(|&(_, v)| v);
                Some(Phi { dst: i.dst?, init: from(l.pre)?, back: from(l.body)? })
            }
            _ => None,
        })
        .collect()
}

fn push(f: &mut Func, block: usize, ty: FTy, op: Op, like: usize) -> Val {
    let loc = f.blocks[like].insts.last().map(|i| i.loc).unwrap_or_default();
    let dst = f.new_val_pub(ty);
    f.blocks[block].insts.push(Inst { dst: Some(dst), ty, op, loc });
    dst
}

fn branch(cond: Val, then_bb: usize, else_bb: usize) -> Term {
    Term::BrCond { cond, then_bb: then_bb as BlockId, else_bb: else_bb as BlockId }
}

/// `limit - reach` would wrap for a small limit; such loops stay scalar.
fn build_guard(f: &mut Func, l: &Loop, new: &New) -> Val {
    let reach = push(f, new.guard, l.ty, Op::Const(FACTOR as i128 - 1), l.body);
    let fits = push(f, new.guard, FTy::Bool, Op::Cmp { op: CmpOp::Ge, ty: l.ty, a: l.limit, b: reach }, l.body);
    f.blocks[new.guard].term = branch(fits, new.entry, l.head);
    push(f, new.entry, l.ty, Op::Bin(BinOp::Sub, l.limit, reach), l.body)
}

fn build_entry(f: &mut Func, l: &Loop, new: &New, phis: &[Phi], short: Val) {
    let init = phis.iter().find(|p| p.dst == l.iv).expect("the counter is a loop phi").init;
    let ok = push(f, new.entry, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: l.ty, a: init, b: short }, l.body);
    f.blocks[new.entry].term = branch(ok, new.wide, l.head);
}

/// Returns one value map per copy: original value of the loop -> its copy.
fn build_wide(f: &mut Func, l: &Loop, new: &New, phis: &[Phi], short: Val) -> Vec<HashMap<Val, Val>> {
    let mut first: HashMap<Val, Val> = HashMap::default();
    for p in phis {
        let ty = f.val_ty(p.dst);
        first.insert(p.dst, fresh(f, p.dst, ty));
    }
    let body: Vec<Inst> = f.blocks[l.body].insts.iter().filter(|i| !matches!(i.op, Op::Phi { .. })).cloned().collect();
    let mut copies = vec![first];
    let body_reads_step = is_read(&body, l.next);
    for j in 0..FACTOR {
        if j > 0 {
            let prev = &copies[j - 1];
            let next = phis.iter().map(|p| (p.dst, resolve(prev, p.back))).collect();
            copies.push(next);
        }
        copy_body(f, l, new.wide, &body, &mut copies[j]);
        // A last step that the body also reads (`a[m] = a[m + 1]`) stays on the
        // chain: counted from the first, it would keep that counter alive past
        // the step and cost a move back into it.
        if j > 0 && !(j == FACTOR - 1 && body_reads_step) {
            step_from_first(f, l, new.wide, &copies, j);
        }
    }
    let last = &copies[FACTOR - 1];
    let next = resolve(last, l.next);
    for p in phis {
        let dst = copies[0][&p.dst];
        let incoming = vec![(new.entry as BlockId, p.init), (new.wide as BlockId, resolve(last, p.back))];
        let loc = f.blocks[l.head].insts[0].loc;
        let ty = f.val_ty(dst);
        f.blocks[new.wide].insts.insert(0, Inst { dst: Some(dst), ty, op: Op::Phi { incoming }, loc });
    }
    let more = push(f, new.wide, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: l.ty, a: next, b: short }, l.body);
    f.blocks[new.wide].term = branch(more, new.wide, new.tail.unwrap_or(l.head));
    copies
}

fn copy_body(f: &mut Func, l: &Loop, to: usize, body: &[Inst], map: &mut HashMap<Val, Val>) {
    for inst in body {
        let mut c = inst.clone();
        // Inside the unrolled loop `iv + FACTOR - 1 < limit`, so the step of
        // one provably cannot overflow.
        if c.dst == Some(l.next) {
            if let Op::CheckedBin { a, b, .. } = c.op {
                c.op = Op::Bin(BinOp::Add, a, b);
            }
        }
        crate::unroll::map_all(&mut c.op, map);
        if let Some(d) = inst.dst {
            let ty = f.val_ty(d);
            let nv = fresh(f, d, ty);
            map.insert(d, nv);
            c.dst = Some(nv);
        }
        f.blocks[to].insts.push(c);
    }
}

/// A bottom-tested loop compares the step in its own body; that read does not
/// count.
fn is_read(body: &[Inst], v: Val) -> bool {
    let mut uses = Vec::new();
    body.iter().filter(|i| !matches!(i.op, Op::Cmp { .. })).for_each(|i| i.op.uses(&mut uses));
    uses.contains(&v)
}

/// Counts copy `j` from the counter of the whole pass instead of from the copy
/// before it. A chain `i+1`, `+1`, `+1` keeps every step alive for the next one;
/// `i+k` is read by its own accesses only, so the code generator can put `k`
/// into their address displacement.
fn step_from_first(f: &mut Func, l: &Loop, to: usize, copies: &[HashMap<Val, Val>], j: usize) {
    let next = resolve(&copies[j], l.next);
    let at = f.blocks[to].insts.iter().position(|i| i.dst == Some(next)).expect("the step was copied");
    let loc = f.blocks[to].insts[at].loc;
    let steps = f.new_val_pub(l.ty);
    let op = Op::Const(j as i128 + 1);
    f.blocks[to].insts.insert(at, Inst { dst: Some(steps), ty: l.ty, op, loc });
    f.blocks[to].insts[at + 1].op = Op::Bin(BinOp::Add, resolve(&copies[0], l.iv), steps);
}

fn fresh(f: &mut Func, like: Val, ty: FTy) -> Val {
    let v = f.new_val_pub(ty);
    if f.no_coalesce.contains(&like) {
        f.no_coalesce.insert(v);
    }
    v
}

fn resolve(map: &HashMap<Val, Val>, v: Val) -> Val {
    map.get(&v).copied().unwrap_or(v)
}

fn build_tail(f: &mut Func, l: &Loop, tail: usize, join: usize, copies: &[HashMap<Val, Val>]) {
    let next = resolve(&copies[FACTOR - 1], l.next);
    let more = push(f, tail, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: l.ty, a: next, b: l.limit }, l.body);
    f.blocks[tail].term = branch(more, l.body, join);
    f.blocks[join].term = Term::Br(l.exit as BlockId);
}

/// A bottom-tested loop now has two ways out, which meet in `join`: everything
/// read behind the loop comes from a phi there.
fn reroute_outside(f: &mut Func, l: &Loop, new: &New, tail: usize, copies: &[HashMap<Val, Val>]) {
    let inside = [l.body, new.guard, new.entry, new.wide, tail, new.join];
    let defs: HashSet<Val> = f.blocks[l.body].insts.iter().filter_map(|i| i.dst).collect();
    let mut live: Vec<Val> = Vec::new();
    for (bi, block) in f.blocks.iter_mut().enumerate() {
        if inside.contains(&bi) {
            continue;
        }
        let mut uses = Vec::new();
        for inst in &mut block.insts {
            if let Op::Phi { incoming } = &mut inst.op {
                incoming.iter_mut().filter(|(q, _)| *q as usize == l.body).for_each(|e| e.0 = new.join as BlockId);
            }
            inst.op.uses(&mut uses);
        }
        crate::unroll::term_uses(&block.term, &mut uses);
        for u in uses {
            if defs.contains(&u) && !live.contains(&u) {
                live.push(u);
            }
        }
    }
    let mut rename: HashMap<Val, Val> = HashMap::default();
    for v in live {
        let incoming = vec![(l.body as BlockId, v), (tail as BlockId, resolve(&copies[FACTOR - 1], v))];
        let ty = f.val_ty(v);
        let loc = f.blocks[l.body].insts[0].loc;
        let nv = fresh(f, v, ty);
        f.blocks[new.join].insts.push(Inst { dst: Some(nv), ty, op: Op::Phi { incoming }, loc });
        rename.insert(v, nv);
    }
    for (bi, block) in f.blocks.iter_mut().enumerate() {
        if inside.contains(&bi) {
            continue;
        }
        block.insts.iter_mut().for_each(|i| crate::unroll::map_all(&mut i.op, &rename));
        crate::unroll::map_term(&mut block.term, &rename);
    }
}

fn rewire_loop(f: &mut Func, l: &Loop, new: &New, phis: &[Phi], copies: &[HashMap<Val, Val>]) {
    let last = &copies[FACTOR - 1];
    // where the wide loop hands over to the scalar one
    let from = new.tail.unwrap_or(new.wide);
    for inst in &mut f.blocks[l.head].insts {
        let Op::Phi { incoming } = &mut inst.op else { continue };
        let p = phis.iter().find(|p| Some(p.dst) == inst.dst).expect("collected above");
        incoming.retain(|(q, _)| *q as usize != l.pre);
        incoming.push((new.guard as BlockId, p.init));
        incoming.push((new.entry as BlockId, p.init));
        incoming.push((from as BlockId, resolve(last, p.back)));
        incoming.sort_by_key(|(q, _)| *q);
    }
    if l.bottom_tested() {
        if let Term::BrCond { else_bb, .. } = &mut f.blocks[l.body].term {
            *else_bb = new.join as BlockId;
        }
    }
    crate::unroll::retarget(&mut f.blocks[l.pre].term, l.head as BlockId, new.guard as BlockId);
}
