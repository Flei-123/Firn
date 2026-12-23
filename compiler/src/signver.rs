// SPDX-License-Identifier: MPL-2.0
use crate::fir::{BlockId, CmpOp, Func, Op, Term, Val};
use crate::fx::HashSet;
use crate::region;

const MAX_BLOCKS: usize = 64;
const MAX_INSTS: usize = 400;
const MAX_GUARDED_PARAMS: usize = 3;

pub(crate) fn run(f: &mut Func) -> bool {
    if std::env::var_os("FIRN_NO_SIGNVER").is_some() {
        return false;
    }
    let entry = match entry_target(f) {
        Some(e) => e,
        None => return false,
    };
    let mut guards = guard_params(f);
    if guards.is_empty() || trial_gain(f, entry, &guards) == 0 {
        return false;
    }
    let full = trial_gain(f, entry, &guards);
    let mut k = 0;
    while k < guards.len() && guards.len() > 1 {
        let mut fewer = guards.clone();
        fewer.remove(k);
        if trial_gain(f, entry, &fewer) == full {
            guards = fewer;
        } else {
            k += 1;
        }
    }
    match version(f, entry, &guards) {
        Some(layout) => {
            layout.apply(f);
            true
        }
        None => false,
    }
}

struct Layout {
    base: BlockId,
    region_len: usize,
    guard_ids: Vec<BlockId>,
}

impl Layout {
    fn apply(&self, f: &mut Func) {
        let total = f.blocks.len() as BlockId;
        let mut order: Vec<BlockId> = vec![0];
        order.extend(self.guard_ids.iter().copied().filter(|&g| g != 0));
        order.extend(self.base..self.base + 1 + self.region_len as BlockId);
        let placed: HashSet<BlockId> = order.iter().copied().collect();
        order.extend((0..total).filter(|b| !placed.contains(b)));
        crate::inline::apply_block_order(f, &order);
    }
}

fn entry_target(f: &Func) -> Option<BlockId> {
    if f.blocks.is_empty() || f.blocks.len() > MAX_BLOCKS || f.constant_time || f.interrupt || !f.secret.is_empty() {
        return None;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return None;
    }
    if f.blocks.iter().map(|b| b.insts.len()).sum::<usize>() > MAX_INSTS {
        return None;
    }
    if f.blocks.iter().flat_map(|b| b.insts.iter()).any(|i| !region::clonable(&i.op)) {
        return None;
    }
    match f.blocks[0].term {
        Term::Br(s) if s != 0 && (s as usize) < f.blocks.len() => Some(s),
        _ => None,
    }
}

fn guard_params(f: &Func) -> Vec<Val> {
    f.params
        .iter()
        .enumerate()
        .filter(|(_, t)| t.signed())
        .map(|(i, _)| i as Val)
        .take(MAX_GUARDED_PARAMS)
        .collect()
}

fn trial_gain(f: &Func, entry: BlockId, guards: &[Val]) -> usize {
    let first_clone = f.blocks.len();
    let mut g = f.clone();
    if version(&mut g, entry, guards).is_none() {
        return 0;
    }
    let in_loop = crate::inline::loop_blocks(&g);
    crate::rangecheck::nonneg_signed_index_masks(&g)
        .iter()
        .filter(|(bi, _, _)| *bi >= first_clone && in_loop.get(*bi).copied().unwrap_or(false))
        .count()
}

fn reachable(f: &Func, from: BlockId) -> Vec<BlockId> {
    let mut seen: HashSet<BlockId> = HashSet::default();
    let mut stack = vec![from];
    while let Some(b) = stack.pop() {
        if !seen.insert(b) {
            continue;
        }
        f.blocks[b as usize].term.for_each_succ(|s| stack.push(s));
    }
    let mut out: Vec<BlockId> = seen.into_iter().collect();
    out.sort_unstable();
    out
}

fn version(f: &mut Func, entry: BlockId, guards: &[Val]) -> Option<Layout> {
    let region = reachable(f, entry);
    if region.contains(&0) {
        return None;
    }
    let inside: HashSet<BlockId> = region.iter().copied().collect();
    let closed = region.iter().flat_map(|&b| &f.blocks[b as usize].insts).all(|i| match &i.op {
        Op::Phi { incoming } => incoming.iter().all(|(p, _)| *p == 0 || inside.contains(p)),
        _ => true,
    });
    if !closed {
        return None;
    }
    let copy = region::clone_region(f, &region, 0, entry);
    let negative = |f: &mut Func, at: BlockId, v: Val| region::compare_with(f, at, CmpOp::Lt, f.val_ty(v), v, 0);
    let guard_ids = region::emit_guards(f, 0, entry, copy.pad, guards, &negative);
    Some(Layout { base: copy.pad, region_len: region.len(), guard_ids })
}
