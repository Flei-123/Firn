// SPDX-License-Identifier: MPL-2.0
//! The tests in front of a vector loop that keep its memory accesses apart: what it stores must
//! not be what another access reads within the same chunk.

use crate::fir::{BinOp, CmpOp, FTy, Op, Val};
use crate::vectorize::Plan;
use crate::vectorize::build::Em;

enum Cnd {
    Le(Val, Val),
    Eq(Val, Val),
}

fn any_of(em: &mut Em, alts: &[Cnd]) {
    let ok = em.f.add_block();
    for (i, c) in alts.iter().enumerate() {
        let cond = match c {
            Cnd::Le(a, b) => em.op(FTy::Bool, Op::Cmp { op: CmpOp::Le, ty: FTy::U64, a: *a, b: *b }),
            Cnd::Eq(a, b) => em.op(FTy::Bool, Op::Cmp { op: CmpOp::Eq, ty: FTy::U64, a: *a, b: *b }),
        };
        if i + 1 < alts.len() {
            let nx = em.f.add_block();
            em.branch(cond, ok, nx);
            em.cur = nx;
        } else {
            let fail = em.fail;
            em.branch(cond, ok, fail);
        }
    }
    em.cur = ok;
}

/// The first address of every key, and the guards for `count` elements from there on. `identical`
/// allows two keys of one element size to be the same memory: element `i` of one is then element
/// `i` of the other, which only holds while the stores happen in program order.
pub(crate) fn guard_overlaps(em: &mut Em, plan: &Plan, count: Val, identical: bool) -> Option<Vec<Val>> {
    let mut first: Vec<Val> = Vec::new();
    for k in &plan.keys {
        let mut b = em.mat(plan, k.base)?;
        let from = em.f.val_types[b as usize];
        if from != FTy::Ptr {
            b = em.op(FTy::Ptr, Op::Cast { src: b, from });
        }
        let off = em.make_const(FTy::I64, (plan.s + k.c) * k.e as i128);
        first.push(em.op(FTy::Ptr, Op::PtrAdd { base: b, off }));
    }
    let mut lo: Vec<Val> = Vec::new();
    let mut hi: Vec<Val> = Vec::new();
    for (i, k) in plan.keys.iter().enumerate() {
        let l = em.op(FTy::U64, Op::Cast { src: first[i], from: FTy::Ptr });
        let ek = em.make_const(FTy::U64, k.e as i128);
        let span = em.op(FTy::U64, Op::Bin(BinOp::Mul, count, ek));
        lo.push(l);
        hi.push(em.op(FTy::U64, Op::Bin(BinOp::Add, l, span)));
    }
    for (si, &sk) in plan.store_keys.iter().enumerate() {
        if plan.store_keys[..si].contains(&sk) {
            continue;
        }
        for ok in 0..plan.keys.len() {
            if ok == sk || (plan.store_keys.contains(&ok) && ok < sk) {
                continue;
            }
            let mut alts = Vec::new();
            if identical && plan.keys[sk].e == plan.keys[ok].e {
                alts.push(Cnd::Eq(lo[sk], lo[ok]));
            }
            alts.push(Cnd::Le(hi[sk], lo[ok]));
            alts.push(Cnd::Le(hi[ok], lo[sk]));
            any_of(em, &alts);
        }
        for &il in &plan.inv_loads {
            let sz = (em.f.val_types[il as usize].bits() / 8).max(1) as i128;
            let (pos, ii) = *plan.defs.get(&il)?;
            let addr = match &em.f.blocks[plan.chain[pos]].insts[ii].op {
                Op::Load { addr } => *addr,
                _ => return None,
            };
            let a = em.mat(plan, addr)?;
            let au = em.op(FTy::U64, Op::Cast { src: a, from: FTy::Ptr });
            let szc = em.make_const(FTy::U64, sz);
            let ae = em.op(FTy::U64, Op::Bin(BinOp::Add, au, szc));
            any_of(em, &[Cnd::Le(ae, lo[sk]), Cnd::Le(hi[sk], au)]);
        }
    }
    Some(first)
}
