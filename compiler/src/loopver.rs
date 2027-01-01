// SPDX-License-Identifier: MPL-2.0
//! One question in front of a loop instead of one overflow check per access.
//!
//! `p + i * 8` can only overflow while `p` or the bound of `i` is absurdly large, but `p` comes
//! from a call and nothing is known about it. So the loop is copied, and every value that decides
//! about its checks is compared with [`LIMIT`] once, on the way in. Behind these tests `bce`
//! proves the checks of the copy away; if a test fails, the original loop runs, with every check
//! and every panic exactly where it was.
//!
//! An index into a fixed-size array is tested the same way: the value it enters the loop with is
//! compared with the length, which is all a counter that only goes down needs (`hi` of a
//! reversal). For `outside + counter` see `loopver_offset.rs`. The copy is kept only if the range
//! analysis then really drops a check.
//!
//! Runs once, after the inliner and before partial unrolling. `FIRN_NO_LOOPVER=1` switches it off.

use crate::fir::{BinOp, Block, BlockId, CmpOp, FTy, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};
use crate::region;

/// Above every user space address, and small enough that `(i * 64 + k) * 64 + p` still fits.
const LIMIT: i128 = 1 << 48;
const MAX_FUNC_BLOCKS: usize = 400;
/// A tokenizer loop with its inner loops is about 55 blocks.
const MAX_LOOP_BLOCKS: usize = 64;
const MAX_LOOP_INSTS: usize = 400;
const MAX_TESTED_VALUES: usize = 8;
const MAX_VERSIONS: usize = 16;

/// A loop with one way in, one way back and one place it leaves to.
struct Loop {
    before: BlockId,
    head: BlockId,
    exit: BlockId,
    region: Vec<BlockId>,
}

/// Where the blocks of a version belong: in front of the head they replace.
struct Placement {
    head: BlockId,
    blocks: Vec<BlockId>,
}

pub(crate) fn run(f: &mut Func) -> bool {
    let numbered = f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i);
    let refused = f.constant_time || f.interrupt || !f.secret.is_empty() || !numbered;
    if refused || f.blocks.len() > MAX_FUNC_BLOCKS || checks_in(&f.blocks, None) == 0 {
        return false;
    }
    if std::env::var_os("FIRN_NO_LOOPVER").is_some() {
        return false;
    }
    let mut placements = Vec::new();
    let mut covered: HashSet<BlockId> = HashSet::default();
    for l in loops(f) {
        if placements.len() == MAX_VERSIONS || l.region.iter().any(|b| covered.contains(b)) {
            continue;
        }
        if let Some((better, blocks)) = try_version(f, &l) {
            *f = better;
            covered.extend(&l.region);
            placements.push(Placement { head: l.head, blocks });
        }
    }
    if placements.is_empty() {
        return false;
    }
    put_in_place(f, &placements);
    true
}

fn is_overflow_check(i: &Inst) -> bool {
    i.ty == FTy::U64 && matches!(i.op, Op::CheckedBin { op: BinOp::Add | BinOp::Mul, .. })
}

/// The checks a version can be worth: overflow of an address, or an index into a fixed array.
fn is_versionable_check(i: &Inst) -> bool {
    is_overflow_check(i) || matches!(i.op, Op::CheckedIdx { .. })
}

fn checks_in(blocks: &[Block], only: Option<&[BlockId]>) -> usize {
    let counted = |b: &&Block| only.map_or(true, |o| o.contains(&b.id));
    blocks.iter().filter(counted).flat_map(|b| &b.insts).filter(|i| is_versionable_check(i)).count()
}

/// The loops worth a look, outermost first: one test in front of a nest beats one per inner loop.
fn loops(f: &Func) -> Vec<Loop> {
    let preds = crate::mem2reg::preds(f);
    let dom = crate::mem2reg::dominators(f);
    let mut found = Vec::new();
    for (latch, b) in f.blocks.iter().enumerate() {
        for head in b.term.successors() {
            if dom.has(latch, head as usize) {
                found.extend(shape(f, &preds, &dom, head as usize, latch));
            }
        }
    }
    found.sort_by_key(|l| std::cmp::Reverse(l.region.len()));
    found
}

fn shape(f: &Func, preds: &[Vec<usize>], dom: &crate::mem2reg::Dom, head: usize, latch: usize) -> Option<Loop> {
    let body = crate::licm::natural_loop(head, latch, preds);
    let before = crate::licm::preheader_of(f, head, &body, preds)?;
    if body.len() > MAX_LOOP_BLOCKS || preds[head].len() != 2 {
        return None;
    }
    let mut region: Vec<BlockId> = body.iter().map(|b| *b as BlockId).collect();
    region.sort_unstable();
    let insts = || region.iter().flat_map(|&b| &f.blocks[b as usize].insts);
    let copyable = |i: &Inst| region::clonable(&i.op) && !matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. });
    if insts().count() > MAX_LOOP_INSTS || !insts().all(copyable) || checks_in(&f.blocks, Some(&region)) == 0 {
        return None;
    }
    let mut exits: Vec<BlockId> = region.iter().flat_map(|&b| f.blocks[b as usize].term.successors()).collect();
    exits.retain(|t| !body.contains(&(*t as usize)));
    exits.sort_unstable();
    exits.dedup();
    match exits[..] {
        // A way around the loop (its first test in front) is fine: then nobody behind it reads a
        // value of the loop directly. A way back from behind the loop is not.
        [exit] if preds[exit as usize].iter().all(|p| body.contains(p) || !dom.has(*p, head)) => {
            Some(Loop { before: before as BlockId, head: head as BlockId, exit, region })
        }
        _ => None,
    }
}

/// A value from in front of the loop, and the bound the copy may assume it stays below.
struct Tested {
    value: Val,
    below: i128,
}

/// The unknown values from outside the loop that its checks and its tests are about.
fn deciding_values(f: &Func, region: &[BlockId]) -> Vec<Tested> {
    let insts = || region.iter().flat_map(|&b| &f.blocks[b as usize].insts);
    let inside: HashSet<Val> = insts().filter_map(|i| i.dst).collect();
    let consts = crate::opt::const_map(f);
    let unknown = |v: Val| !inside.contains(&v) && !consts.contains_key(&v);
    let mut out: Vec<Tested> = Vec::new();
    let mut add = |value: Val, below: i128| match out.iter_mut().find(|t| t.value == value) {
        Some(t) => t.below = t.below.min(below),
        None => out.push(Tested { value, below }),
    };
    for (value, below) in crate::loopver_offset::offset_bounds(f, region, &inside) {
        if unknown(value) {
            add(value, below);
        }
    }
    for i in insts() {
        let operands = match &i.op {
            Op::CheckedBin { a, b, .. } if is_overflow_check(i) => [*a, *b],
            Op::Cmp { ty: FTy::U64, a, b, .. } => [*a, *b],
            Op::CheckedIdx { idx, len, .. } => {
                for v in entry_values(f, *idx, &inside).into_iter().filter(|&v| unknown(v)) {
                    add(v, *len as i128);
                }
                continue;
            }
            _ => continue,
        };
        for v in operands {
            // Copy propagation removes casts, so an address can be an `i64` or still be a pointer.
            let word = matches!(f.val_ty(v), FTy::U64 | FTy::I64 | FTy::Ptr);
            if word && unknown(v) {
                add(v, LIMIT);
            }
        }
    }
    out
}

/// What `idx` is when it comes into the region: itself if it is from outside, or the outside
/// operands of the phi it is.
fn entry_values(f: &Func, idx: Val, inside: &HashSet<Val>) -> Vec<Val> {
    if !inside.contains(&idx) {
        return vec![idx];
    }
    let def = f.blocks.iter().flat_map(|b| &b.insts).find(|i| i.dst == Some(idx));
    match def.map(|i| &i.op) {
        Some(Op::Phi { incoming }) => incoming.iter().map(|&(_, v)| v).filter(|v| !inside.contains(v)).collect(),
        _ => Vec::new(),
    }
}

/// A copy of the function with the loop in two versions, if that proves any check away.
fn try_version(f: &Func, l: &Loop) -> Option<(Func, Vec<BlockId>)> {
    let values = deciding_values(f, &l.region);
    if values.is_empty() || values.len() > MAX_TESTED_VALUES {
        return None;
    }
    let mut g = f.clone();
    let copy = region::clone_region(&mut g, &l.region, l.before, l.head);
    let tested: Vec<Val> = values.iter().map(|t| t.value).collect();
    let too_large = |f: &mut Func, at: BlockId, v: Val| {
        let below = values.iter().find(|t| t.value == v).map_or(LIMIT, |t| t.below);
        region::compare_with(f, at, CmpOp::Ge, FTy::U64, v, below)
    };
    let guards = region::emit_guards(&mut g, l.before, l.head, copy.pad, &tested, &too_large);
    join_exit(&mut g, l, &copy);
    crate::rangecheck::remove_provable_arith_checks(&mut g);
    let mut copied: Vec<BlockId> = l.region.iter().map(|b| copy.blocks[b]).collect();
    if checks_in(&g.blocks, Some(&copied)) == checks_in(&f.blocks, Some(&l.region)) {
        return None;
    }
    let mut blocks = guards[1..].to_vec();
    blocks.push(copy.pad);
    blocks.append(&mut copied);
    Some((g, blocks))
}

/// Both versions leave to the same block: its phis get the edges of the copy, and a value of the
/// loop that is read behind it becomes a phi of the two.
fn join_exit(f: &mut Func, l: &Loop, copy: &region::Copy) {
    let exit = l.exit as usize;
    for i in f.blocks[exit].insts.iter_mut() {
        if let Op::Phi { incoming } = &mut i.op {
            let fresh: Vec<(BlockId, Val)> = incoming
                .iter()
                .filter_map(|(p, v)| Some((*copy.blocks.get(p)?, copy.vals.get(v).copied().unwrap_or(*v))))
                .collect();
            incoming.extend(fresh);
        }
    }
    let leaving: Vec<BlockId> =
        l.region.iter().copied().filter(|&b| f.blocks[b as usize].term.successors().contains(&l.exit)).collect();
    let mut joined: HashMap<Val, Val> = HashMap::default();
    let mut phis: Vec<Inst> = Vec::new();
    for v in read_behind(f, l, copy) {
        let phi = f.new_val_pub(f.val_ty(v));
        let mut incoming: Vec<(BlockId, Val)> = leaving.iter().map(|&b| (b, v)).collect();
        incoming.extend(leaving.iter().map(|b| (copy.blocks[b], copy.vals[&v])));
        phis.push(Inst::new(Some(phi), f.val_ty(v), Op::Phi { incoming }));
        joined.insert(v, phi);
    }
    for_each_outside(f, l, copy, &mut |v| {
        if let Some(phi) = joined.get(v) {
            *v = *phi;
        }
    });
    f.blocks[exit].insts.splice(0..0, phis);
}

fn read_behind(f: &mut Func, l: &Loop, copy: &region::Copy) -> Vec<Val> {
    let mut out: Vec<Val> = Vec::new();
    for_each_outside(f, l, copy, &mut |v| {
        if copy.vals.contains_key(v) {
            out.push(*v);
        }
    });
    out.sort_unstable();
    out.dedup();
    out
}

/// Every operand outside both versions, except what the edges into the exit carry.
fn for_each_outside(f: &mut Func, l: &Loop, copy: &region::Copy, visit: &mut dyn FnMut(&mut Val)) {
    let copied: HashSet<BlockId> = copy.blocks.values().copied().collect();
    for b in f.blocks.iter_mut() {
        if copy.blocks.contains_key(&b.id) || copied.contains(&b.id) {
            continue;
        }
        for i in b.insts.iter_mut() {
            if b.id != l.exit || !matches!(i.op, Op::Phi { .. }) {
                i.op.for_each_use_mut(&mut *visit);
            }
        }
        match &mut b.term {
            Term::BrCond { cond, .. } => visit(cond),
            Term::Switch { val, .. } => visit(val),
            Term::Ret(Some(v)) => visit(v),
            _ => {}
        }
    }
}

fn put_in_place(f: &mut Func, placements: &[Placement]) {
    let moved: HashSet<BlockId> = placements.iter().flat_map(|p| p.blocks.iter().copied()).collect();
    let mut order: Vec<BlockId> = Vec::with_capacity(f.blocks.len());
    for b in 0..f.blocks.len() as BlockId {
        for p in placements.iter().filter(|p| p.head == b) {
            order.extend(&p.blocks);
        }
        if !moved.contains(&b) {
            order.push(b);
        }
    }
    crate::inline::apply_block_order(f, &order);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `for i in 0..n { sum += *(p + i * 8) }` with `p` and `n` unknown, returning `sum`.
    fn summing_loop() -> Func {
        let mut f = Func::new("t", vec![FTy::U64, FTy::U64], FTy::U64);
        let (head, body, end) = (f.add_block(), f.add_block(), f.add_block());
        let zero = f.push(0, FTy::U64, Op::Const(0));
        f.set_term(0, Term::Br(head));
        let i = f.push(head, FTy::U64, Op::Phi { incoming: vec![(0, zero)] });
        let sum = f.push(head, FTy::U64, Op::Phi { incoming: vec![(0, zero)] });
        let cond = f.push(head, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: i, b: 1 });
        f.set_term(head, Term::BrCond { cond, then_bb: body, else_bb: end });
        let (eight, one) = (f.push(body, FTy::U64, Op::Const(8)), f.push(body, FTy::U64, Op::Const(1)));
        let checked = |op, a, b| Op::CheckedBin { op, a, b, msg: "overflow".into() };
        let offset = f.push(body, FTy::U64, checked(BinOp::Mul, i, eight));
        let address = f.push(body, FTy::U64, checked(BinOp::Add, 0, offset));
        let pointer = f.push(body, FTy::Ptr, Op::Cast { src: address, from: FTy::U64 });
        let item = f.push(body, FTy::U64, Op::Load { addr: pointer });
        let next_sum = f.push(body, FTy::U64, Op::Bin(BinOp::Add, sum, item));
        let next = f.push(body, FTy::U64, Op::Bin(BinOp::Add, i, one));
        f.set_term(body, Term::Br(head));
        for (at, v) in [(0, next), (1, next_sum)] {
            if let Op::Phi { incoming } = &mut f.blocks[head as usize].insts[at].op {
                incoming.push((body, v));
            }
        }
        f.set_term(end, Term::Ret(Some(sum)));
        f
    }

    #[test]
    fn one_version_keeps_its_checks_and_the_other_has_none() {
        let mut f = summing_loop();
        assert_eq!(checks_in(&f.blocks, None), 2);
        assert!(run(&mut f));
        assert_eq!(checks_in(&f.blocks, None), 2);
        let loads = f.blocks.iter().flat_map(|b| &b.insts).filter(|i| matches!(i.op, Op::Load { .. })).count();
        assert_eq!(loads, 2);
        f.verify_phis().expect("phis");
    }

    #[test]
    fn a_value_of_the_loop_is_joined_behind_it() {
        let mut f = summing_loop();
        assert!(run(&mut f));
        let end = f.blocks.iter().find(|b| matches!(b.term, Term::Ret(_))).expect("exit");
        let Term::Ret(Some(v)) = end.term else { panic!("no result") };
        let Op::Phi { incoming } = &end.insts[0].op else { panic!("no phi") };
        assert_eq!((end.insts[0].dst, incoming.len()), (Some(v), 2));
    }

    #[test]
    fn a_way_around_the_loop_keeps_its_value() {
        let mut f = summing_loop();
        let around = f.add_block();
        let cond = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Eq, ty: FTy::U64, a: 1, b: 0 });
        let Term::Br(head) = f.blocks[0].term else { panic!("no loop") };
        let end = f.blocks.iter().find(|b| matches!(b.term, Term::Ret(_))).expect("exit").id;
        let Term::Ret(Some(sum)) = f.blocks[end as usize].term else { panic!("no result") };
        f.set_term(around, Term::Br(end));
        let result = f.new_val_pub(FTy::U64);
        let incoming = vec![(head, sum), (around, 0)];
        f.blocks[end as usize].insts.push(Inst::new(Some(result), FTy::U64, Op::Phi { incoming }));
        f.blocks[end as usize].term = Term::Ret(Some(result));
        let before = f.add_block();
        f.set_term(before, Term::Br(head));
        f.blocks[0].term = Term::BrCond { cond, then_bb: around, else_bb: before };
        for i in f.blocks[head as usize].insts.iter_mut() {
            if let Op::Phi { incoming } = &mut i.op {
                incoming.iter_mut().filter(|(p, _)| *p == 0).for_each(|(p, _)| *p = before);
            }
        }
        assert!(run(&mut f));
        f.verify_phis().expect("phis");
        let end = f.blocks.iter().find(|b| matches!(b.term, Term::Ret(_))).expect("exit");
        let Op::Phi { incoming } = &end.insts[0].op else { panic!("no phi") };
        assert_eq!(incoming.len(), 3);
    }

    #[test]
    fn versions_are_not_versioned_again() {
        let mut f = summing_loop();
        assert!(run(&mut f));
        assert!(!run(&mut f));
    }
}
