// SPDX-License-Identifier: MPL-2.0
use crate::fir::{Block, BlockId, CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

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
    if f.blocks.iter().flat_map(|b| b.insts.iter()).any(|i| !clonable(&i.op)) {
        return None;
    }
    match f.blocks[0].term {
        Term::Br(s) if s != 0 && (s as usize) < f.blocks.len() => Some(s),
        _ => None,
    }
}

fn clonable(op: &Op) -> bool {
    !matches!(
        op,
        Op::Alloca { .. }
            | Op::GcAddr { .. }
            | Op::Select { .. }
            | Op::Barrier { .. }
            | Op::SecureZero { .. }
            | Op::Asm { .. }
            | Op::MmioLoad { .. }
            | Op::MmioStore { .. }
    )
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

fn remap_term(t: &Term, vals: &HashMap<Val, Val>, blocks: &HashMap<BlockId, BlockId>) -> Term {
    let mv = |v: Val| vals.get(&v).copied().unwrap_or(v);
    let mb = |b: BlockId| blocks[&b];
    match t {
        Term::Br(b) => Term::Br(mb(*b)),
        Term::BrCond { cond, then_bb, else_bb } => {
            Term::BrCond { cond: mv(*cond), then_bb: mb(*then_bb), else_bb: mb(*else_bb) }
        }
        Term::Switch { val, ty, cases, default } => Term::Switch {
            val: mv(*val),
            ty: *ty,
            cases: cases.iter().map(|(k, b)| (*k, mb(*b))).collect(),
            default: mb(*default),
        },
        Term::Ret(v) => Term::Ret(v.map(mv)),
        Term::Unset => Term::Unset,
    }
}

fn version(f: &mut Func, entry: BlockId, guards: &[Val]) -> Option<Layout> {
    let region = reachable(f, entry);
    if region.contains(&0) {
        return None;
    }
    let base = f.blocks.len() as BlockId;
    let entry_pad = base;
    let mut block_map: HashMap<BlockId, BlockId> = HashMap::default();
    for (k, &b) in region.iter().enumerate() {
        block_map.insert(b, base + 1 + k as BlockId);
    }
    let region_set: HashSet<BlockId> = region.iter().copied().collect();
    for &b in &region {
        for inst in &f.blocks[b as usize].insts {
            if let Op::Phi { incoming } = &inst.op {
                if incoming.iter().any(|(p, _)| *p != 0 && !region_set.contains(p)) {
                    return None;
                }
            }
        }
    }
    let mut val_map: HashMap<Val, Val> = HashMap::default();
    for &b in &region {
        let defs: Vec<Val> = f.blocks[b as usize].insts.iter().filter_map(|i| i.dst).collect();
        for d in defs {
            let nv = f.new_val_pub(f.val_ty(d));
            val_map.insert(d, nv);
        }
    }
    f.blocks.push(Block { id: entry_pad, insts: Vec::new(), term: Term::Br(block_map[&entry]) });
    for &b in &region {
        let src = f.blocks[b as usize].clone();
        let mut insts = src.insts;
        for inst in insts.iter_mut() {
            inst.dst = inst.dst.map(|d| val_map[&d]);
            if let Op::Phi { incoming } = &mut inst.op {
                for (p, v) in incoming.iter_mut() {
                    *p = if *p == 0 { entry_pad } else { block_map[p] };
                    *v = val_map.get(v).copied().unwrap_or(*v);
                }
                incoming.sort_by_key(|(p, _)| *p);
            } else {
                inst.op.for_each_use_mut(|v| {
                    if let Some(n) = val_map.get(v) {
                        *v = *n;
                    }
                });
            }
        }
        let term = remap_term(&src.term, &val_map, &block_map);
        f.blocks.push(Block { id: block_map[&b], insts, term });
    }
    let guard_ids = emit_guards(f, entry, entry_pad, guards);
    Some(Layout { base, region_len: region.len(), guard_ids })
}

fn emit_guards(f: &mut Func, slow: BlockId, fast: BlockId, guards: &[Val]) -> Vec<BlockId> {
    let slow_from_entry: Vec<(usize, Val)> = f.blocks[slow as usize]
        .insts
        .iter()
        .enumerate()
        .filter_map(|(i, inst)| inst.op.phi_value(0).map(|v| (i, v)))
        .collect();
    let mut ids: Vec<BlockId> = vec![0];
    for _ in 1..guards.len() {
        let id = f.blocks.len() as BlockId;
        f.blocks.push(Block { id, insts: Vec::new(), term: Term::Unset });
        ids.push(id);
    }
    for (k, &param) in guards.iter().enumerate() {
        let here = ids[k];
        let next = if k + 1 < guards.len() { ids[k + 1] } else { fast };
        let ty = f.val_ty(param);
        let zero = f.push(here, ty, Op::Const(0));
        let neg = f.push(here, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty, a: param, b: zero });
        f.blocks[here as usize].term = Term::BrCond { cond: neg, then_bb: slow, else_bb: next };
        if k > 0 {
            for &(i, v) in &slow_from_entry {
                if let Op::Phi { incoming } = &mut f.blocks[slow as usize].insts[i].op {
                    incoming.push((here, v));
                    incoming.sort_by_key(|(p, _)| *p);
                }
            }
        }
    }
    ids
}
