// SPDX-License-Identifier: MPL-2.0
//! Jump threading: an edge on which the condition of a join is already known goes to its
//! target directly.
//!
//! ```text
//! bbJ: %c = phi.bool [bbA false, bbB true]; %v = phi [bbA %a, bbB %b]; brcond %c, T, E
//! ```
//!
//! becomes `bbA -> E` and `bbB -> T`. This is what remains of every `Option` or result flag
//! once the producer and the consumer are embedded into one body.
//!
//! An incoming value is also known when the predecessor has just branched on it, which is
//! what `a && b` and `a || b` leave behind:
//!
//! ```text
//! bbA: brcond %a, bbB, bbJ;  bbJ: %c = phi.bool [bbA %a, bbB %b]; brcond %c, T, E
//! ```
//!
//! Here `bbA -> bbJ` is the arm on which `%a` is false, so that edge goes to `E`.
//!
//! The values of the join may be read further down, where two ways now meet that used to be
//! one. They travel through stack cells for a moment and `mem2reg` builds the new phis.
//! `threading.rs` handles the joins that hold nothing but a computed condition.

use crate::fir::{BlockId, FTy, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};
use crate::mem2reg::{is_untouchable, preds, promote_allocas};

/// Threaded edges per function and call; a bound against graphs that keep offering one.
const MAX_EDGES: usize = 256;

struct Phi {
    dst: Val,
    ty: FTy,
    incoming: HashMap<BlockId, Val>,
}

struct Join {
    block: usize,
    phis: Vec<Phi>,
    /// predecessor and the arm it is known to take
    edges: Vec<(BlockId, BlockId)>,
}

pub(crate) fn run(f: &mut Func) -> usize {
    if f.constant_time || !f.has_phi() || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return 0;
    }
    let mut threaded = 0;
    while threaded < MAX_EDGES {
        let Some(join) = find(f) else { break };
        threaded += join.edges.len();
        apply(f, &join);
    }
    if threaded > 0 {
        promote_allocas(f);
    }
    threaded
}

fn find(f: &Func) -> Option<Join> {
    let constants: HashMap<Val, bool> = f
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|i| match i.op {
            Op::Const(c) if i.ty == FTy::Bool => Some((i.dst?, c != 0)),
            _ => None,
        })
        .collect();
    let preds = preds(f);
    let reachable = reachable_without(f, None);
    // a second way into a loop body would leave no single loop header
    let mut joins = (1..f.blocks.len()).filter_map(|j| join_at(f, j, &constants));
    joins.find(|join| !is_loop_header(f, &preds, &reachable, join.block))
}

/// Which blocks does the entry reach on paths that avoid `without`?
fn reachable_without(f: &Func, without: Option<usize>) -> Vec<bool> {
    let mut seen = vec![false; f.blocks.len()];
    let mut stack = vec![0];
    while let Some(b) = stack.pop() {
        if Some(b) == without || std::mem::replace(&mut seen[b], true) {
            continue;
        }
        f.blocks[b].term.for_each_succ(|s| stack.push(s as usize));
    }
    seen
}

/// Is one of the predecessors of `j` only reached through `j`? Not asked of `mem2reg`'s
/// dominators: with dead blocks around they name too few.
fn is_loop_header(f: &Func, preds: &[Vec<usize>], reachable: &[bool], j: usize) -> bool {
    let outside = reachable_without(f, Some(j));
    preds[j].iter().any(|&p| reachable[p] && !outside[p])
}

fn join_at(f: &Func, j: usize, constants: &HashMap<Val, bool>) -> Option<Join> {
    let block = &f.blocks[j];
    let Term::BrCond { cond, then_bb, else_bb } = block.term else { return None };
    if then_bb == else_bb || then_bb as usize == j || else_bb as usize == j {
        return None;
    }
    let mut phis = Vec::new();
    for i in &block.insts {
        let (Some(dst), Op::Phi { incoming }) = (i.dst, &i.op) else { return None };
        if f.is_secret(dst) {
            return None;
        }
        phis.push(Phi { dst, ty: i.ty, incoming: incoming.iter().copied().collect() });
    }
    let condition = phis.iter().find(|p| p.dst == cond)?;
    let mut edges: Vec<(BlockId, BlockId)> = condition
        .incoming
        .iter()
        .filter(|(p, _)| **p as usize != j)
        .filter_map(|(p, v)| {
            let known = constants.get(v).copied().or_else(|| tested_on_edge(f, *p, j, *v))?;
            Some((*p, if known { then_bb } else { else_bb }))
        })
        .collect();
    edges.sort_unstable();
    if edges.is_empty() || read_by_untouchable(f, &phis) {
        return None;
    }
    Some(Join { block: j, phis, edges })
}

/// The value of `v` on the edge `pred -> join`, if `pred` branches on `v` and only one of
/// its arms leads to the join.
fn tested_on_edge(f: &Func, pred: BlockId, join: usize, v: Val) -> Option<bool> {
    match f.blocks[pred as usize].term {
        Term::BrCond { cond, then_bb, else_bb } if cond == v && then_bb != else_bb => {
            Some(then_bb as usize == join)
        }
        _ => None,
    }
}

fn read_by_untouchable(f: &Func, phis: &[Phi]) -> bool {
    let mut used = Vec::new();
    for i in f.blocks.iter().flat_map(|b| &b.insts).filter(|i| is_untouchable(&i.op)) {
        i.op.uses(&mut used);
    }
    phis.iter().any(|p| used.contains(&p.dst))
}

/// Values of the join that are read outside of it.
fn escaping(f: &Func, join: &Join) -> HashSet<Val> {
    let own: HashSet<Val> = join.phis.iter().map(|p| p.dst).collect();
    let mut used = Vec::new();
    for (_, b) in f.blocks.iter().enumerate().filter(|(bi, _)| *bi != join.block) {
        for i in &b.insts {
            match &i.op {
                // the entry for the edge out of the join itself stays as it is
                Op::Phi { incoming } => {
                    used.extend(incoming.iter().filter(|(p, _)| *p as usize != join.block).map(|(_, v)| *v))
                }
                op => op.uses(&mut used),
            }
        }
        term_uses(&b.term, &mut used);
    }
    used.into_iter().filter(|v| own.contains(v)).collect()
}

fn term_uses(t: &Term, out: &mut Vec<Val>) {
    match t {
        Term::BrCond { cond, .. } => out.push(*cond),
        Term::Switch { val, .. } => out.push(*val),
        Term::Ret(Some(v)) => out.push(*v),
        _ => {}
    }
}

fn term_uses_mut(t: &mut Term) -> Option<&mut Val> {
    match t {
        Term::BrCond { cond, .. } => Some(cond),
        Term::Switch { val, .. } => Some(val),
        Term::Ret(Some(v)) => Some(v),
        _ => None,
    }
}

/// Value of the join -> its stack cell and type.
type Cells = HashMap<Val, (Val, FTy)>;

fn load(f: &mut Func, b: usize, cells: &Cells, v: Val) -> Val {
    let (cell, ty) = cells[&v];
    f.push(b as BlockId, ty, Op::Load { addr: cell })
}

/// Every read outside the join goes through the cell.
fn read_from_cells(f: &mut Func, join: &Join, cells: &Cells) {
    let mut at_end: Vec<(usize, usize, usize)> = Vec::new(); // block, phi, entry
    for bi in (0..f.blocks.len()).filter(|&bi| bi != join.block) {
        let old = std::mem::take(&mut f.blocks[bi].insts);
        for mut inst in old {
            if let Op::Phi { incoming } = &inst.op {
                for (k, (p, v)) in incoming.iter().enumerate() {
                    if *p as usize != join.block && cells.contains_key(v) {
                        at_end.push((bi, f.blocks[bi].insts.len(), k));
                    }
                }
            } else {
                let mut used = Vec::new();
                inst.op.uses(&mut used);
                used.sort_unstable();
                used.dedup();
                for d in used.into_iter().filter(|d| cells.contains_key(d)) {
                    let fresh = load(f, bi, cells, d);
                    inst.op.for_each_use_mut(|v| {
                        if *v == d {
                            *v = fresh;
                        }
                    });
                }
            }
            f.blocks[bi].insts.push(inst);
        }
        let mut term = f.blocks[bi].term.clone();
        if let Some(v) = term_uses_mut(&mut term) {
            if cells.contains_key(v) {
                *v = load(f, bi, cells, *v);
                f.blocks[bi].term = term;
            }
        }
    }
    // a phi operand is read at the end of the predecessor it comes from
    for (bi, ii, k) in at_end {
        let Op::Phi { incoming } = &f.blocks[bi].insts[ii].op else { continue };
        let (pred, d) = incoming[k];
        let fresh = load(f, pred as usize, cells, d);
        if let Op::Phi { incoming } = &mut f.blocks[bi].insts[ii].op {
            incoming[k].1 = fresh;
        }
    }
}

fn retarget(t: &mut Term, from: BlockId, to: BlockId) {
    let redirect = |b: &mut BlockId| {
        if *b == from {
            *b = to;
        }
    };
    match t {
        Term::Br(b) => redirect(b),
        Term::BrCond { then_bb, else_bb, .. } => {
            redirect(then_bb);
            redirect(else_bb);
        }
        Term::Switch { cases, default, .. } => {
            cases.iter_mut().for_each(|(_, b)| redirect(b));
            redirect(default);
        }
        Term::Ret(_) | Term::Unset => {}
    }
}

/// The block that replaces the way `pred -> join -> target`.
fn bypass(f: &mut Func, join: &Join, cells: &Cells, pred: BlockId, target: BlockId) {
    let next = f.add_block();
    // no predecessor is dominated by the join (no loop header), so none of these is a value of it
    let values: HashMap<Val, Val> = join.phis.iter().map(|p| (p.dst, p.incoming[&pred])).collect();
    for p in &join.phis {
        if let Some(&(cell, ty)) = cells.get(&p.dst) {
            f.push_void(next, ty, Op::Store { addr: cell, val: values[&p.dst] });
        }
    }
    f.blocks[next as usize].term = Term::Br(target);
    let from_join = join.block as BlockId;
    retarget(&mut f.blocks[pred as usize].term, from_join, next);
    for inst in f.blocks[target as usize].insts.iter_mut() {
        let Op::Phi { incoming } = &mut inst.op else { continue };
        if let Some(&(_, v)) = incoming.iter().find(|(p, _)| *p == from_join) {
            // `next` is the highest block number, so the list stays sorted
            incoming.push((next, values.get(&v).copied().unwrap_or(v)));
        }
    }
}

fn apply(f: &mut Func, join: &Join) {
    let mut needed: Vec<Val> = escaping(f, join).into_iter().collect();
    needed.sort_unstable();
    let cells: Cells = needed
        .into_iter()
        .map(|d| {
            let ty = join.phis.iter().find(|p| p.dst == d).map_or(FTy::U64, |p| p.ty);
            let size = ty.bytes().max(1);
            (d, (f.alloca(size, size), ty))
        })
        .collect();
    read_from_cells(f, join, &cells);
    for p in &join.phis {
        if let Some(&(cell, ty)) = cells.get(&p.dst) {
            f.push_void(join.block as BlockId, ty, Op::Store { addr: cell, val: p.dst });
        }
    }
    for &(pred, target) in &join.edges {
        bypass(f, join, &cells, pred, target);
    }
    drop_edges(&mut f.blocks[join.block].insts, &join.edges);
}

fn drop_edges(insts: &mut [Inst], edges: &[(BlockId, BlockId)]) {
    for inst in insts {
        let Op::Phi { incoming } = &mut inst.op else { continue };
        incoming.retain(|(p, _)| edges.iter().all(|(e, _)| e != p));
        // a join nobody reaches keeps its definitions (the inliner copies value by value)
        if incoming.is_empty() {
            inst.op = Op::Const(0);
        }
    }
}

#[cfg(test)]
#[path = "jumpthread_tests.rs"]
mod tests;
