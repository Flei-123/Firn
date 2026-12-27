// SPDX-License-Identifier: MPL-2.0
//! A chain of `if x == K` tests becomes one `Term::Switch`, which the back ends lower to a jump table.
//!
//! The first block of a chain may compute anything; every further link holds only constants and the
//! one comparison, so nothing with an effect moves. Late pass: the range analyses still see branches.

use crate::fir::{BlockId, CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

/// Below this a few compares are cheaper than the bounds check plus indirect jump of a table.
const MIN_CASES: usize = 6;

struct Test {
    value: Val,
    ty: FTy,
    case: i128,
    cond: Val,
    hit: BlockId,
    miss: BlockId,
}

struct Chain {
    head: usize,
    value: Val,
    ty: FTy,
    /// `(tested in block, constant, target)`; the first link is the head.
    links: Vec<(BlockId, i128, BlockId)>,
    default: BlockId,
}

struct Info {
    consts: HashMap<Val, i128>,
    uses: HashMap<Val, usize>,
    preds: Vec<usize>,
}

fn info(f: &Func) -> Info {
    let mut consts = HashMap::default();
    let mut uses: HashMap<Val, usize> = HashMap::default();
    let mut preds = vec![0; f.blocks.len()];
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Op::Const(c), Some(d)) = (&i.op, i.dst) {
                consts.insert(d, i.ty.truncate(*c));
            }
            buf.clear();
            i.op.uses(&mut buf);
            buf.iter().for_each(|u| *uses.entry(*u).or_default() += 1);
        }
        match &b.term {
            Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } | Term::Ret(Some(v)) => {
                *uses.entry(*v).or_default() += 1
            }
            _ => {}
        }
        for s in b.term.successors() {
            preds[s as usize] += 1;
        }
    }
    Info { consts, uses, preds }
}

/// The block ends in `if x == K`.
fn test_of(f: &Func, info: &Info, at: usize) -> Option<Test> {
    let block = &f.blocks[at];
    let Term::BrCond { cond, then_bb, else_bb } = block.term else { return None };
    let compare = block.insts.iter().find(|i| i.dst == Some(cond))?;
    let Op::Cmp { op: CmpOp::Eq, ty, a, b } = compare.op else { return None };
    if ty.is_float() || then_bb == else_bb {
        return None;
    }
    let (value, case) = match (info.consts.get(&a), info.consts.get(&b)) {
        (None, Some(&k)) => (a, k),
        (Some(&k), None) => (b, k),
        _ => return None,
    };
    Some(Test { value, ty, case, cond, hit: then_bb, miss: else_bb })
}

/// A further link: reached only from the one before, and it does nothing but the comparison.
fn link_of(f: &Func, info: &Info, at: BlockId) -> Option<Test> {
    let at = at as usize;
    let test = test_of(f, info, at)?;
    let only_test = f.blocks[at].insts.iter().all(|i| matches!(i.op, Op::Const(_)) || i.dst == Some(test.cond));
    (only_test && info.preds[at] == 1 && info.uses.get(&test.cond) == Some(&1)).then_some(test)
}

/// Both edges into `target` become one edge of the switch, so its phis must not tell them apart.
fn same_phi_values(f: &Func, target: BlockId, a: BlockId, b: BlockId) -> bool {
    f.blocks[target as usize].insts.iter().all(|i| {
        let Op::Phi { incoming } = &i.op else { return true };
        let from = |p: BlockId| incoming.iter().find(|(q, _)| *q == p).map(|(_, v)| *v);
        from(a) == from(b)
    })
}

fn agrees_with_links(f: &Func, links: &[(BlockId, i128, BlockId)], from: BlockId, target: BlockId) -> bool {
    links.iter().filter(|l| l.2 == target).all(|l| same_phi_values(f, target, l.0, from))
}

fn chain_at(f: &Func, info: &Info, head: usize) -> Option<Chain> {
    let first = test_of(f, info, head)?;
    let mut links = vec![(head as BlockId, first.case, first.hit)];
    let mut cases = HashSet::default();
    cases.insert(first.case);
    let mut default = first.miss;
    while let Some(next) = link_of(f, info, default) {
        let at = default;
        if next.value != first.value || next.ty != first.ty || !cases.insert(next.case) {
            break;
        }
        if at as usize == head || !agrees_with_links(f, &links, at, next.hit) {
            break;
        }
        links.push((at, next.case, next.hit));
        default = next.miss;
    }
    // The default edge leaves from the last link and may land on a case target as well.
    while links.len() >= MIN_CASES {
        let last = links[links.len() - 1].0;
        if agrees_with_links(f, &links, last, default) {
            return Some(Chain { head, value: first.value, ty: first.ty, links, default });
        }
        links.pop();
        default = last;
    }
    None
}

/// A block of its own on the edge `head -> target`, so that phi copies for `target` run on that edge only.
fn edge_to(f: &mut Func, chain: &Chain, target: BlockId, from: BlockId) -> BlockId {
    if f.blocks[target as usize].phi_count() == 0 {
        return target;
    }
    let edge = f.add_block();
    f.blocks[edge as usize].term = Term::Br(target);
    for inst in &mut f.blocks[target as usize].insts {
        if let Op::Phi { incoming } = &mut inst.op {
            let value = incoming.iter().find(|(q, _)| *q == from).map(|(_, v)| *v);
            incoming.retain(|(q, _)| !chain.links.iter().any(|l| l.0 == *q));
            incoming.extend(value.map(|v| (edge, v)));
        }
    }
    edge
}

fn rewrite(f: &mut Func, chain: &Chain) {
    // Constants of the links may be used further down; the head dominates all of that.
    for &(at, _, _) in &chain.links[1..] {
        let block = &mut f.blocks[at as usize];
        let (consts, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut block.insts).into_iter().partition(|i| matches!(i.op, Op::Const(_)));
        block.insts = rest;
        f.blocks[chain.head].insts.extend(consts);
    }
    let mut edges: HashMap<BlockId, BlockId> = HashMap::default();
    let mut cases = Vec::new();
    for &(from, case, target) in &chain.links {
        let edge = match edges.get(&target) {
            Some(&e) => e,
            None => {
                let e = edge_to(f, chain, target, from);
                edges.insert(target, e);
                e
            }
        };
        cases.push((case, edge));
    }
    let last = chain.links[chain.links.len() - 1].0;
    let default = match edges.get(&chain.default) {
        Some(&e) => e,
        None => edge_to(f, chain, chain.default, last),
    };
    cases.sort_by_key(|c| c.0);
    f.blocks[chain.head].term = Term::Switch { val: chain.value, ty: chain.ty, cases, default };
}

/// Run it; returns the number of switches built. The caller removes the unreachable links.
pub fn run(f: &mut Func) -> usize {
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return 0;
    }
    let mut built = 0;
    // A head stands in front of its links in block order, so the first hit is the longest chain.
    let mut taken: HashSet<usize> = HashSet::default();
    let mut info_now = info(f);
    for head in 0..f.blocks.len() {
        if taken.contains(&head) {
            continue;
        }
        let Some(chain) = chain_at(f, &info_now, head) else { continue };
        taken.extend(chain.links.iter().map(|l| l.0 as usize));
        rewrite(f, &chain);
        info_now = info(f);
        built += 1;
    }
    built
}
