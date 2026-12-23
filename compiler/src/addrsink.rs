// SPDX-License-Identifier: MPL-2.0
//! **Round TEMPO 15** -- an address `base + k` is copied in front of each of
//! its memory accesses, right before register allocation (`addrsink`).
//!
//! ## Why
//!
//! x86 has `[reg + disp32]` in every memory operand. The code generator
//! folds `base + k` into the access -- but only when the address has ONE
//! reader standing right behind it (`regalloc.rs::foldable_addresses`).
//! After `cse` an address that is loaded AND stored (`l3_dct3_9`: nine
//! floats from `y`, `y+8`, ... and nine results back to the same places) is
//! one value with two readers, far apart. It gets a register of its own for
//! the whole function and costs an `lea` -- nine registers and nine
//! instructions for what the addressing does for free.
//!
//! ## What is done
//!
//! For a value `d = ptradd base, k` (or a 64-bit `add` of a constant) whose
//! EVERY reader is the address operand of a load or store (scalar or
//! vector), each reader gets its own copy `d' = ptradd base, k` right in
//! front of it, and the original goes. Each copy then has exactly the shape
//! the existing fold wants. The base lives a little longer (up to the last
//! access instead of the last address computation); the addresses do not
//! live at all.
//!
//! That can cost registers elsewhere, so the register allocator runs on
//! BOTH versions and keeps this one only if it leaves no more values in the
//! frame than the original (`regalloc.rs::emit_func_ra`).
//!
//! `FIRN_NO_ADDRSINK=1` switches it off.

use crate::fir::{BinOp, FTy, Func, Inst, Op, Term, Val};
use crate::simd::SimdKind;
use crate::fx::HashMap;

/// The copy with sunk addresses, or `None` when there is nothing to sink.
pub fn sink(f: &Func) -> Option<Func> {
    let r = crate::idxreuse::run(f);
    let x = crate::idxsink::sink(r.as_ref().unwrap_or(f)).or(r);
    let x_ref: &Func = x.as_ref().unwrap_or(f);
    let c = crate::chainsink::sink(x_ref).or(x);
    let c_ref: &Func = c.as_ref().unwrap_or(f);
    let a = sink_consts(c_ref);
    let base: &Func = a.as_ref().or(c.as_ref()).unwrap_or(f);
    match sink_globals(base) {
        Some(g) => Some(g),
        None => a.or(c),
    }
}

/// GAPS-GLOBAL: every reader of a `globaladdr` gets its own copy right in front of it, so the
/// address of a `static` lives for one access instead of a whole loop (or function). Done only
/// when EVERY reader is the address of a load/store or the base of a `ptradd`/64-bit `add`
/// (anything else keeps the address in a register anyway). `regalloc.rs::foldable_addresses`
/// then names the symbol in the access (`[rip + sym]`, or `[sym + idx*F]` on non-PIC ELF).
/// `FIRN_NO_GFOLD=1` switches it off.
fn sink_globals(f: &Func) -> Option<Func> {
    if std::env::var_os("FIRN_NO_GFOLD").is_some() || !f.secret.is_empty() || f.constant_time {
        return None;
    }
    let indexed_ok = !crate::target::windows() && !crate::target::pic();
    let nv = f.val_types.len();
    let mut defs = vec![0u32; nv];
    let mut cand: HashMap<Val, (String, FTy)> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                if let Some(c) = defs.get_mut(d as usize) {
                    *c += 1;
                }
                if let Op::GlobalAddr { name } = &i.op {
                    cand.insert(d, (name.clone(), i.ty));
                }
            }
        }
    }
    cand.retain(|d, _| defs.get(*d as usize) == Some(&1));
    if cand.is_empty() {
        return None;
    }
    let mut bad: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    let mut nreaders: HashMap<Val, u32> = HashMap::default();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for u in &buf {
                if !cand.contains_key(u) {
                    continue;
                }
                let ok = match &i.op {
                    Op::Load { addr } => addr == u,
                    Op::Store { addr, val } => addr == u && val != u,
                    Op::PtrAdd { base, off } => indexed_ok && base == u && off != u,
                    Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => indexed_ok && (x == u) != (y == u),
                    _ => false,
                };
                if ok {
                    *nreaders.entry(*u).or_insert(0) += 1;
                } else {
                    bad.insert(*u);
                }
            }
        }
        let tv: Option<Val> = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            bad.insert(v);
        }
    }
    // worth it only when the address is read more than once (a single reader right behind it
    // is folded already) or far from its definition; keep it simple: >= 1 reader, not bad
    let sinkable: crate::fx::HashSet<Val> = cand
        .keys()
        .copied()
        .filter(|d| !bad.contains(d) && nreaders.get(d).copied().unwrap_or(0) >= 1)
        .collect();
    if sinkable.is_empty() {
        return None;
    }
    let mut g = f.clone();
    for bi in 0..g.blocks.len() {
        let old = std::mem::take(&mut g.blocks[bi].insts);
        let mut out: Vec<Inst> = Vec::with_capacity(old.len() + 8);
        for mut i in old {
            if let Some(d) = i.dst {
                if sinkable.contains(&d) {
                    continue;
                }
            }
            let mut pre: Vec<Inst> = Vec::new();
            let loc = i.loc;
            i.op.for_each_use_mut(|v| {
                if sinkable.contains(v) {
                    let (name, ty) = cand[v].clone();
                    let nd = g.new_val_pub(ty);
                    pre.push(Inst::like(Some(nd), ty, Op::GlobalAddr { name }, loc));
                    *v = nd;
                }
            });
            out.extend(pre);
            out.push(i);
        }
        g.blocks[bi].insts = out;
    }
    Some(g)
}

fn sink_consts(f: &Func) -> Option<Func> {
    if std::env::var_os("FIRN_NO_ADDRSINK").is_some() || !f.secret.is_empty() || f.constant_time {
        return None;
    }
    let nv = f.val_types.len();
    let mut consts: HashMap<Val, i128> = HashMap::default();
    let mut defs = vec![0u32; nv];
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                if let Some(c) = defs.get_mut(d as usize) {
                    *c += 1;
                }
                if let Op::Const(k) = i.op {
                    consts.insert(d, k);
                }
            }
        }
    }
    // candidates: d -> (the defining op to copy, its type)
    let globals: crate::fx::HashSet<Val> = f
        .blocks
        .iter()
        .flat_map(|b| b.insts.iter())
        .filter(|i| matches!(i.op, Op::GlobalAddr { .. }))
        .filter_map(|i| i.dst)
        .collect();
    let mut cand: HashMap<Val, (Op, FTy)> = HashMap::default();
    let mut far_ok: HashMap<Val, usize> = HashMap::default();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            let d = match i.dst {
                Some(d) if defs.get(d as usize) == Some(&1) => d,
                _ => continue,
            };
            let k = match &i.op {
                Op::PtrAdd { off, .. } => consts.get(off).copied(),
                Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => {
                    match (consts.get(x), consts.get(y)) {
                        (None, Some(k)) => Some(*k),
                        (Some(k), None) => Some(*k),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(k) = k {
                // the fold takes displacements 0 ..= i32::MAX (a negative one
                // would stay an `lea` per copy -- worse than one shared)
                let k64 = (k as u64) as i64;
                if (0..=i32::MAX as i64).contains(&k64) {
                    cand.insert(d, (i.op.clone(), i.ty));
                    if matches!(&i.op, Op::PtrAdd { base, .. } if globals.contains(base)) {
                        far_ok.insert(d, bi);
                    }
                }
            }
        }
    }
    if cand.is_empty() {
        return None;
    }
    // every reader must be a memory access through it; count them
    let mut readers: HashMap<Val, u32> = HashMap::default();
    let mut near: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    let mut bad: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in b.insts.iter() {
            buf.clear();
            i.op.uses(&mut buf);
            for u in &buf {
                if !cand.contains_key(u) {
                    continue;
                }
                let ok = match &i.op {
                    Op::Load { addr } => addr == u,
                    Op::Store { addr, val } => addr == u && val != u,
                    Op::Simd { kind: SimdKind::Load, args, .. } => args.len() == 1 && args[0] == *u,
                    Op::Simd { kind: SimdKind::Store | SimdKind::Store64, args, .. } => {
                        args.len() == 2 && args[0] == *u && args[1] != *u
                    }
                    _ => false,
                };
                if ok {
                    *readers.entry(*u).or_insert(0) += 1;
                    if far_ok.get(u) != Some(&bi) {
                        continue;
                    }
                    near.insert(*u);
                } else {
                    bad.insert(*u);
                }
            }
        }
        let tv: Option<Val> = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            bad.insert(v);
        }
    }
    let far_single = |d: &Val| {
        far_ok.contains_key(d) && !near.contains(d) && std::env::var_os("FIRN_NO_FARSINK").is_none()
    };
    // Only addresses with two or more readers: a single reader either
    // stands right behind (folded already) or the sinking buys one `lea`
    // for a longer base -- not worth a second allocation.
    let sinkable: crate::fx::HashSet<Val> = cand
        .keys()
        .copied()
        .filter(|d| {
            let n = readers.get(d).copied().unwrap_or(0);
            !bad.contains(d) && (n >= 2 || (n == 1 && far_single(d)))
        })
        .collect();
    if sinkable.is_empty() {
        return None;
    }
    let mut g = f.clone();
    for bi in 0..g.blocks.len() {
        let old = std::mem::take(&mut g.blocks[bi].insts);
        let mut out: Vec<Inst> = Vec::with_capacity(old.len() + 8);
        for mut i in old {
            if let Some(d) = i.dst {
                if sinkable.contains(&d) {
                    continue; // the original goes; every reader has its copy
                }
            }
            let addr_slot: Option<&mut Val> = match &mut i.op {
                Op::Load { addr } => Some(addr),
                Op::Store { addr, .. } => Some(addr),
                Op::Simd { kind: SimdKind::Load | SimdKind::Store | SimdKind::Store64, args, .. } => {
                    args.get_mut(0)
                }
                _ => None,
            };
            if let Some(a) = addr_slot {
                if sinkable.contains(a) {
                    let (op, ty) = cand[a].clone();
                    let nd = g.new_val_pub(ty);
                    out.push(Inst::like(Some(nd), ty, op, i.loc));
                    *a = nd;
                }
            }
            out.push(i);
        }
        g.blocks[bi].insts = out;
    }
    Some(g)
}
