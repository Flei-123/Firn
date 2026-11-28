// SPDX-License-Identifier: MPL-2.0
//! Guard split: the entry guard of a self-recursive function runs at the
//! recursive call sites instead of inside the callee.
//!
//! A function like `fib` starts with a cheap pure test that returns a value
//! computed from the arguments (`if n < 2 { return n }`). Most dynamic calls
//! hit that test, so most of the call cost (frame, saves, return) is spent on
//! calls that do nothing. The pass copies the test and its return value to
//! every self call site; only calls that fail the test stay real calls.
//!
//! The guard is found either in `bb0` (`brcond` right there) or, after
//! `tailrec` made a loop, in the loop header, where the header phis are
//! replaced by the values flowing in from `bb0`.

use crate::fir::{Block, BlockId, FTy, Func, Inst, Module, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

const MAX_GUARD_INSTS: usize = 12;
const MAX_SITES_PER_FUNC: usize = 4;

struct Guard {
    insts: Vec<Inst>,
    b0_len: usize,
    phis: Vec<(Val, Val)>,
    cond: Val,
    ret_on_then: bool,
    ret_val: Option<Val>,
}

fn simple(op: &Op) -> bool {
    matches!(
        op,
        Op::Const(_) | Op::Bin(..) | Op::BinWrapSat { .. } | Op::Cmp { .. } | Op::Un(..) | Op::Cast { .. } | Op::PtrAdd { .. }
    )
}

fn preds_of(f: &Func, b: u32) -> usize {
    f.blocks.iter().filter(|x| x.term.successors().contains(&b)).count()
}

fn find_guard(f: &Func) -> Option<Guard> {
    if f.constant_time || !f.secret.is_empty() || f.interrupt || f.inline_hint == Some(false) {
        return None;
    }
    let b0 = f.blocks.first()?;
    if b0.insts.iter().any(|i| !simple(&i.op)) {
        return None;
    }
    let insts: Vec<Inst> = b0.insts.clone();
    let guard = match &b0.term {
        Term::BrCond { then_bb, else_bb, .. } => guard_in(f, insts.clone(), insts.len(), Vec::new(), b0, 0).or_else(|| {
            if !x86_64() {
                return None;
            }
            [*else_bb, *then_bb].into_iter().find_map(|via| guard_behind_dispatch(f, insts.clone(), via))
        }),
        Term::Br(h) if *h != 0 => guard_in_header(f, insts, 0, *h),
        _ => None,
    };
    guard.filter(|g| g.ret_val.is_some() || x86_64())
}

fn x86_64() -> bool {
    crate::target::active() == crate::target::Target::X86_64
}

fn guard_behind_dispatch(f: &Func, insts: Vec<Inst>, via: BlockId) -> Option<Guard> {
    let hop = f.blocks.get(via as usize)?;
    match &hop.term {
        Term::Br(h) if hop.insts.is_empty() && *h != 0 && *h != via => guard_in_header(f, insts, via, *h),
        _ => None,
    }
}

fn guard_in_header(f: &Func, mut insts: Vec<Inst>, pred: BlockId, h: BlockId) -> Option<Guard> {
    let b0_len = insts.len();
    let hb = f.blocks.get(h as usize)?;
    let np = hb.phi_count();
    let mut phis: Vec<(Val, Val)> = Vec::new();
    for i in &hb.insts[..np] {
        if let (Some(d), Op::Phi { incoming }) = (i.dst, &i.op) {
            let (_, v) = incoming.iter().find(|(p, _)| *p == pred)?;
            phis.push((d, *v));
        }
    }
    if hb.insts[np..].iter().any(|i| !simple(&i.op)) {
        return None;
    }
    insts.extend(hb.insts[np..].iter().cloned());
    guard_in(f, insts, b0_len, phis, hb, h)
}

fn guard_in(f: &Func, insts: Vec<Inst>, b0_len: usize, phis: Vec<(Val, Val)>, gblock: &Block, gid: BlockId) -> Option<Guard> {
    let (cond, then_bb, else_bb) = match &gblock.term {
        Term::BrCond { cond, then_bb, else_bb } => (*cond, *then_bb, *else_bb),
        _ => return None,
    };
    for (rb, on_then) in [(then_bb, true), (else_bb, false)] {
        if rb == gid || rb == 0 {
            continue;
        }
        let r = match f.blocks.get(rb as usize) {
            Some(r) => r,
            None => continue,
        };
        let rv = match &r.term {
            Term::Ret(v) => *v,
            _ => continue,
        };
        let empty_void = rv.is_none() && r.insts.is_empty();
        if r.phi_count() > 0 || r.insts.iter().any(|i| !simple(&i.op)) || (preds_of(f, rb) != 1 && !empty_void) {
            continue;
        }
        let mut all = insts.clone();
        all.extend(r.insts.iter().cloned());
        if all.len() > MAX_GUARD_INSTS {
            return None;
        }
        return Some(Guard { insts: all, b0_len, phis, cond, ret_on_then: on_then, ret_val: rv });
    }
    None
}

fn expand_site(f: &mut Func, g: &Guard, bi: usize, ii: usize) -> (BlockId, Option<Val>) {
    let (args, dst, ty, loc, name) = match &f.blocks[bi].insts[ii] {
        Inst { dst, ty, op: Op::Call { args, name }, loc } => (args.clone(), *dst, *ty, *loc, name.clone()),
        _ => unreachable!(),
    };
    let mut map: HashMap<Val, Val> = HashMap::default();
    for (k, a) in args.iter().enumerate() {
        map.insert(k as Val, *a);
    }
    let mut copies: Vec<Inst> = Vec::new();
    for (idx, i) in g.insts.iter().enumerate() {
        if idx == g.b0_len {
            for (d, v) in &g.phis {
                let r = *map.get(v).unwrap_or(v);
                map.insert(*d, r);
            }
        }
        let mv = |v: Val| *map.get(&v).unwrap_or(&v);
        let mut op = i.op.clone();
        remap(&mut op, &mv);
        let nd = i.dst.map(|d| {
            let nv = f.val_types.len() as Val;
            f.val_types.push(f.val_types.get(d as usize).copied().unwrap_or(i.ty));
            nv
        });
        if let (Some(d), Some(n)) = (i.dst, nd) {
            map.insert(d, n);
        }
        copies.push(Inst { dst: nd, ty: i.ty, op, loc: i.loc });
    }
    if g.insts.len() <= g.b0_len {
        for (d, v) in &g.phis {
            let r = *map.get(v).unwrap_or(v);
            map.insert(*d, r);
        }
    }
    let mv = |v: Val| *map.get(&v).unwrap_or(&v);
    let cond = mv(g.cond);
    let fast_val = g.ret_val.map(mv);

    let slow_b = f.add_block();
    let join = f.add_block();
    let tail: Vec<Inst> = f.blocks[bi].insts.split_off(ii + 1);
    f.blocks[bi].insts.pop();
    f.blocks[bi].insts.shrink_to_fit();
    let old_term = std::mem::replace(&mut f.blocks[bi].term, Term::Unset);
    if let Some(p) = copies.iter().position(|i| i.dst == Some(cond)) {
        let c = copies.remove(p);
        copies.push(c);
    }
    f.blocks[bi].insts.extend(copies);
    let (t, e) = if g.ret_on_then { (join, slow_b) } else { (slow_b, join) };
    f.blocks[bi].term = Term::BrCond { cond, then_bb: t, else_bb: e };
    let slow_dst = dst.map(|_| {
        let v = f.val_types.len() as Val;
        f.val_types.push(ty);
        v
    });
    f.blocks[slow_b as usize].insts.push(Inst { dst: slow_dst, ty, op: Op::Call { name, args }, loc });
    f.blocks[slow_b as usize].term = Term::Br(join);
    let mut jinsts = Vec::new();
    if let (Some(d), Some(fv), Some(sv)) = (dst, fast_val, slow_dst) {
        jinsts.push(Inst { dst: Some(d), ty, op: Op::Phi { incoming: vec![(bi as u32, fv), (slow_b, sv)] }, loc });
    }
    jinsts.extend(tail);
    f.blocks[join as usize].insts = jinsts;
    f.blocks[join as usize].term = old_term.clone();
    for sb in old_term.successors() {
        let sb = sb as usize;
        if sb >= f.blocks.len() {
            continue;
        }
        let np = f.blocks[sb].phi_count();
        for i in f.blocks[sb].insts[..np].iter_mut() {
            if let Op::Phi { incoming } = &mut i.op {
                for e in incoming.iter_mut() {
                    if e.0 as usize == bi {
                        e.0 = join;
                    }
                }
                incoming.sort_by_key(|(p, _)| *p);
            }
        }
    }
    (slow_b, slow_dst)
}

fn remap(op: &mut Op, mv: &dyn Fn(Val) -> Val) {
    match op {
        Op::Bin(_, a, b) => {
            *a = mv(*a);
            *b = mv(*b);
        }
        Op::BinWrapSat { a, b, .. } => {
            *a = mv(*a);
            *b = mv(*b);
        }
        Op::Cmp { a, b, .. } => {
            *a = mv(*a);
            *b = mv(*b);
        }
        Op::Un(_, a) => *a = mv(*a),
        Op::Cast { src, .. } => *src = mv(*src),
        Op::PtrAdd { base, off } => {
            *base = mv(*base);
            *off = mv(*off);
        }
        _ => {}
    }
}

fn run_func(f: &mut Func) -> usize {
    let g = match find_guard(f) {
        Some(g) => g,
        None => return 0,
    };
    let me = f.name.clone();
    let mut done: HashSet<Val> = HashSet::default();
    let mut slow_blocks: HashSet<BlockId> = HashSet::default();
    let mut n = 0;
    while n < MAX_SITES_PER_FUNC {
        let mut site = None;
        'scan: for (bi, b) in f.blocks.iter().enumerate() {
            if slow_blocks.contains(&(bi as BlockId)) {
                continue;
            }
            for (ii, i) in b.insts.iter().enumerate() {
                if let Op::Call { name, args } = &i.op {
                    let fresh = i.dst.map_or(true, |d| !done.contains(&d));
                    if *name == me && args.len() == f.params.len() && fresh && (i.ty != FTy::Void) == g.ret_val.is_some() {
                        site = Some((bi, ii));
                        break 'scan;
                    }
                }
            }
        }
        let (bi, ii) = match site {
            Some(s) => s,
            None => break,
        };
        let (slow_b, slow_dst) = expand_site(f, &g, bi, ii);
        slow_blocks.insert(slow_b);
        if let Some(d) = slow_dst {
            done.insert(d);
        }
        n += 1;
    }
    n
}

/// Returns the indices of the functions that changed.
pub fn run(m: &mut Module) -> Vec<usize> {
    let mut changed = Vec::new();
    for (i, f) in m.funcs.iter_mut().enumerate() {
        if run_func(f) > 0 {
            changed.push(i);
        }
    }
    changed
}
