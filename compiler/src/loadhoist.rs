// SPDX-License-Identifier: MPL-2.0
use crate::fir::{BinOp, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};
use crate::loadcse::has_memory_effect;
use crate::mem2reg::DomTree;

const MAX_MOVED_PER_BLOCK: usize = 16;
const MAX_REGION_BLOCKS: usize = 16;
const MAX_ROUNDS: usize = 8;

fn enabled() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FIRN_NO_LOADHOIST").is_none())
}

fn checks_enabled() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FIRN_NO_LOADHOIST_CHECKED").is_none())
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Pure,
    IndexCheck,
    Load,
}

fn classify(op: &Op) -> Option<Kind> {
    if crate::mem2reg::is_untouchable(op) {
        return None;
    }
    match op {
        Op::Bin(BinOp::Div, _, _) | Op::Bin(BinOp::Rem, _, _) => None,
        Op::Const(_) | Op::Bin(..) | Op::BinWrapSat { .. } | Op::Cmp { .. } | Op::Un(..) | Op::Cast { .. } | Op::PtrAdd { .. } => {
            Some(Kind::Pure)
        }
        Op::CheckedIdx { .. } | Op::CheckedIdxV { .. } => Some(Kind::IndexCheck),
        Op::Load { .. } => Some(Kind::Load),
        _ => None,
    }
}

fn dominates(tree: &DomTree, a: usize, mut b: usize) -> bool {
    loop {
        if a == b {
            return true;
        }
        let up = tree.idom[b] as usize;
        if up == b {
            return false;
        }
        b = up;
    }
}

fn def_table(f: &Func) -> Vec<Option<(usize, usize)>> {
    let mut defs = vec![None; f.val_types.len()];
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            if let Some(slot) = inst.dst.and_then(|d| defs.get_mut(d as usize)) {
                *slot = Some((bi, ii));
            }
        }
    }
    defs
}

fn region_of(x: usize, head: usize, preds: &[Vec<usize>]) -> Option<Vec<usize>> {
    let mut seen: HashSet<usize> = HashSet::default();
    seen.insert(x);
    seen.insert(head);
    let mut region: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = preds[x].iter().copied().filter(|&p| p != head).collect();
    while let Some(b) = stack.pop() {
        if !seen.insert(b) {
            continue;
        }
        region.push(b);
        if region.len() > MAX_REGION_BLOCKS {
            return None;
        }
        stack.extend(preds[b].iter().copied().filter(|&p| p != head));
    }
    if region.is_empty() {
        return None;
    }
    region.sort_unstable();
    Some(region)
}

fn shape_ok(f: &Func, x: usize, head: usize, region: &[usize], preds: &[Vec<usize>], tree: &DomTree) -> bool {
    let inside = |b: usize| b == x || region.binary_search(&b).is_ok();
    let closed = |b: usize| {
        let mut ok = !matches!(f.blocks[b].term, Term::Ret(_) | Term::Unset);
        f.blocks[b].term.for_each_succ(|s| {
            if !inside(s as usize) {
                ok = false;
            }
        });
        ok
    };
    if !closed(head) || !region.iter().all(|&b| closed(b)) {
        return false;
    }
    if region.iter().any(|&b| !dominates(tree, head, b) || dominates(tree, x, b)) {
        return false;
    }
    let transparent = region.iter().all(|&b| f.blocks[b].insts.iter().all(|i| !has_memory_effect(&i.op)));
    if !transparent {
        return false;
    }
    loops_advance(f, region, preds, tree)
}

fn loop_headers(f: &Func, latch: usize, region: &[usize], tree: &DomTree) -> Vec<usize> {
    let mut headers: Vec<usize> = Vec::new();
    f.blocks[latch].term.for_each_succ(|s| {
        let s = s as usize;
        if region.binary_search(&s).is_ok() && dominates(tree, s, latch) {
            headers.push(s);
        }
    });
    headers
}

fn advances(f: &Func, head: usize, latch: usize, preds: &[Vec<usize>]) -> bool {
    let body = crate::licm::natural_loop(head, latch, preds);
    let mut carried: HashSet<Val> = f.blocks[head]
        .insts
        .iter()
        .filter(|i| matches!(i.op, Op::Phi { .. }))
        .filter_map(|i| i.dst)
        .collect();
    let mut buf: Vec<Val> = Vec::new();
    loop {
        let mut grew = false;
        for &b in body.iter() {
            for inst in f.blocks[b].insts.iter() {
                let Some(d) = inst.dst else { continue };
                if carried.contains(&d) || matches!(inst.op, Op::Load { .. } | Op::Phi { .. }) {
                    continue;
                }
                buf.clear();
                inst.op.uses(&mut buf);
                if buf.iter().any(|v| carried.contains(v)) {
                    carried.insert(d);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    body.iter().any(|&b| {
        f.blocks[b].insts.iter().any(|i| matches!(&i.op, Op::Load { addr } if carried.contains(addr)))
    })
}

fn loops_advance(f: &Func, region: &[usize], preds: &[Vec<usize>], tree: &DomTree) -> bool {
    let mut seen_loop = false;
    for &latch in region {
        for head in loop_headers(f, latch, region, tree) {
            seen_loop = true;
            if !advances(f, head, latch, preds) {
                return false;
            }
        }
    }
    seen_loop
}

fn can_panic(op: &Op) -> bool {
    matches!(
        op,
        Op::CheckedBin { .. }
            | Op::CheckedDiv { .. }
            | Op::CheckedCast { .. }
            | Op::CheckedIdx { .. }
            | Op::CheckedIdxV { .. }
    )
}

fn floor_of(f: &Func, head: usize) -> usize {
    let blk = &f.blocks[head];
    let last_barrier = blk.insts.iter().rposition(|i| has_memory_effect(&i.op) || can_panic(&i.op));
    let after_phis = blk.phi_count();
    last_barrier.map(|k| k + 1).unwrap_or(after_phis).max(after_phis)
}

struct Planner<'a> {
    f: &'a Func,
    x: usize,
    head: usize,
    first: usize,
    defs: &'a [Option<(usize, usize)>],
    tree: &'a DomTree,
    in_x: HashMap<Val, usize>,
}

impl<'a> Planner<'a> {
    fn available(&self, v: Val) -> bool {
        if self.in_x.contains_key(&v) {
            return false;
        }
        match self.defs.get(v as usize).copied().flatten() {
            Some((b, _)) if b == self.head => true,
            Some((b, _)) => dominates(self.tree, b, self.head),
            None => true,
        }
    }

    fn closure(&self, load_ix: usize, chosen: &[bool]) -> Option<Vec<usize>> {
        let blk = &self.f.blocks[self.x];
        let mut out: Vec<usize> = Vec::new();
        let mut stack = vec![load_ix];
        let mut seen: HashSet<usize> = HashSet::default();
        let mut buf: Vec<Val> = Vec::new();
        while let Some(k) = stack.pop() {
            if !seen.insert(k) {
                continue;
            }
            let it = &blk.insts[k];
            match classify(&it.op)? {
                Kind::IndexCheck if !checks_enabled() => return None,
                _ => {}
            }
            out.push(k);
            buf.clear();
            it.op.uses(&mut buf);
            for &v in buf.iter() {
                match self.in_x.get(&v) {
                    Some(&dk) if dk < self.first => return None,
                    Some(&dk) => {
                        if !chosen[dk] {
                            stack.push(dk);
                        }
                    }
                    None => {
                        if !self.available(v) {
                            return None;
                        }
                    }
                }
            }
        }
        Some(out)
    }

    fn plan(&self) -> Option<Vec<usize>> {
        let blk = &self.f.blocks[self.x];
        let mut chosen = vec![false; blk.insts.len()];
        let mut any_load = false;
        for ix in self.first..blk.insts.len() {
            let inst = &blk.insts[ix];
            match classify(&inst.op) {
                Some(Kind::Load) => {
                    if let Some(cl) = self.closure(ix, &chosen) {
                        let guarded = (self.first..ix).all(|k| {
                            !matches!(classify(&blk.insts[k].op), Some(Kind::IndexCheck)) || chosen[k] || cl.contains(&k)
                        });
                        if guarded {
                            for k in cl {
                                chosen[k] = true;
                            }
                            any_load = true;
                        }
                    }
                }
                None if has_memory_effect(&inst.op) => break,
                _ => {}
            }
        }
        let moves: Vec<usize> = (self.first..blk.insts.len()).filter(|&k| chosen[k]).collect();
        if !any_load || moves.len() > MAX_MOVED_PER_BLOCK {
            return None;
        }
        Some(moves)
    }
}

fn leading_load(f: &Func, x: usize) -> bool {
    let blk = &f.blocks[x];
    for inst in blk.insts.iter().skip(blk.phi_count()) {
        match classify(&inst.op) {
            Some(Kind::Load) => return true,
            None if has_memory_effect(&inst.op) => return false,
            _ => {}
        }
    }
    false
}

fn apply(f: &mut Func, x: usize, head: usize, moves: &[usize], floor: usize) {
    let moved: Vec<Inst> = moves.iter().map(|&k| f.blocks[x].insts[k].clone()).collect();
    for &k in moves.iter().rev() {
        f.blocks[x].insts.remove(k);
    }
    let mut at = floor;
    let mut buf: Vec<Val> = Vec::new();
    for inst in moved.iter() {
        buf.clear();
        inst.op.uses(&mut buf);
        for v in buf.iter() {
            if let Some(k) = f.blocks[head].insts.iter().position(|i| i.dst == Some(*v)) {
                at = at.max(k + 1);
            }
        }
    }
    for (n, inst) in moved.into_iter().enumerate() {
        f.blocks[head].insts.insert(at + n, inst);
    }
}

fn hoist_one(f: &mut Func) -> bool {
    let preds = crate::mem2reg::preds(f);
    let tree = crate::mem2reg::idoms(f);
    let defs = def_table(f);
    for x in 0..f.blocks.len() {
        if preds[x].len() < 2 || tree.rpo_num[x] == usize::MAX || !leading_load(f, x) {
            continue;
        }
        let head = tree.idom[x] as usize;
        if head == x {
            continue;
        }
        let Some(region) = region_of(x, head, &preds) else { continue };
        if !shape_ok(f, x, head, &region, &preds, &tree) {
            continue;
        }
        let mut in_x: HashMap<Val, usize> = HashMap::default();
        for (ix, inst) in f.blocks[x].insts.iter().enumerate() {
            if let Some(d) = inst.dst {
                in_x.insert(d, ix);
            }
        }
        let floor = floor_of(f, head);
        let planner = Planner {
            f,
            x,
            head,
            first: f.blocks[x].phi_count(),
            defs: &defs,
            tree: &tree,
            in_x,
        };
        let Some(moves) = planner.plan() else { continue };
        apply(f, x, head, &moves, floor);
        return true;
    }
    false
}

pub(crate) fn run(f: &mut Func) -> bool {
    if !enabled()
        || crate::target::active() != crate::target::Target::X86_64
        || f.constant_time
        || f.interrupt
        || !f.secret.is_empty()
        || f.blocks.len() < 3
        || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i)
    {
        return false;
    }
    let any_backward =
        f.blocks.iter().enumerate().any(|(b, blk)| blk.term.successors().into_iter().any(|s| (s as usize) <= b));
    if !any_backward {
        return false;
    }
    let mut changed = false;
    for _ in 0..MAX_ROUNDS {
        if !hoist_one(f) {
            break;
        }
        changed = true;
    }
    changed
}
