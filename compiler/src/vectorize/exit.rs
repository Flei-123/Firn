// SPDX-License-Identifier: MPL-2.0
//! Behind a vector loop: what it computed becomes the values the scalar loop goes on with.

use crate::fir::{BinOp, BlockId, FTy, Op, Val};
use crate::fx::HashMap;
use crate::simd::SimdKind;
use crate::vectorize::build::Em;
use crate::vectorize::emit::{phi, Heads, Trip};
use crate::vectorize::ops::pair_kind;
use crate::vectorize::Plan;

/// What the vector loop leaves behind: `cur` is the block behind it.
pub(crate) struct Exit {
    pub covered: Val,
    pub accs: Vec<Vec<Val>>,
}

/// Joins the regular end of the vector loop with the bail out in front of a failing chunk.
pub(crate) fn leave_mid_loop(
    em: &mut Em,
    plan: &Plan,
    trip: &Trip,
    (out, latch): (BlockId, BlockId),
    cnt: Val,
    heads: &Heads,
    acc_next: Vec<Vec<Val>>,
) -> Exit {
    let join = em.cur;
    em.cur = out;
    let done = em.op(FTy::U64, Op::Bin(BinOp::Sub, trip.chunks, cnt));
    let shift = em.shape.elements(plan.ebits).trailing_zeros();
    let sh = em.make_const(FTy::U64, i128::from(shift));
    let done = em.op(FTy::U64, Op::Bin(BinOp::Shl, done, sh));
    em.jump(join);
    em.cur = join;
    let covered = em.f.new_val_pub(FTy::U64);
    let mut phis = vec![phi(covered, FTy::U64, vec![(latch, trip.covered), (out, done)])];
    let vector = em.shape.vector();
    let mut accs = Vec::new();
    for (ai, nexts) in acc_next.iter().enumerate() {
        let mut joined = Vec::new();
        for (j, &n) in nexts.iter().enumerate() {
            let p = em.f.new_val_pub(vector);
            phis.push(phi(p, vector, vec![(latch, n), (out, heads.accs[ai][j])]));
            joined.push(p);
        }
        accs.push(joined);
    }
    em.f.blocks[join as usize].insts = phis;
    Exit { covered, accs }
}

/// The values of the loop phis behind the vector loop.
pub(crate) fn values_after(em: &mut Em, plan: &Plan, exit: &Exit) -> Option<HashMap<Val, Val>> {
    let mut new_vals: HashMap<Val, Val> = HashMap::default();
    for iv in &plan.ivs {
        let init = em.mat(plan, iv.init)?;
        let step = match plan.ity {
            FTy::U64 => exit.covered,
            ity => em.op(ity, Op::Cast { src: exit.covered, from: FTy::U64 }),
        };
        let nv = em.op(plan.ity, Op::Bin(BinOp::Add, init, step));
        new_vals.insert(iv.phi, nv);
    }
    for (ai, a) in plan.accs.iter().enumerate() {
        let kind = pair_kind(a.op, a.ty)?;
        let mut v = exit.accs[ai][0];
        for &x in &exit.accs[ai][1..] {
            v = em.vector(kind, v, x);
        }
        let (lane_n, lane_k, lty) =
            if plan.ebits == 64 { (2u8, SimdKind::GetU64, FTy::U64) } else { (4u8, SimdKind::GetU32, FTy::U32) };
        let mut r = em.simd(lane_k, vec![v], 0, lty);
        for l in 1..lane_n {
            let x = em.simd(lane_k, vec![v], l, lty);
            r = em.op(lty, Op::Bin(a.op, r, x));
        }
        if lty != a.ty {
            r = em.op(a.ty, Op::Cast { src: r, from: lty });
        }
        new_vals.insert(a.phi, r);
    }
    Some(new_vals)
}

/// Gives the phis of the scalar loop their new ways in: untouched values from every failed test,
/// the values behind the vector loop from its end. The tests of a wide loop do not come here, they
/// go to the narrow one, which took over the way in from in front of the loop.
pub(crate) fn rejoin_scalar(em: &mut Em, plan: &Plan, new_vals: &HashMap<Val, Val>) {
    let end = em.cur;
    em.jump(em.h);
    let mut fails = std::mem::take(&mut em.fails);
    fails.sort();
    fails.dedup();
    let p = plan.p as BlockId;
    for i in &mut em.f.blocks[plan.h].insts {
        let dst = i.dst;
        let Op::Phi { incoming } = &mut i.op else { continue };
        if let Some(pos) = incoming.iter().position(|(bb, _)| *bb == p) {
            let (_, init) = incoming.remove(pos);
            incoming.extend(fails.iter().map(|&fb| (fb, init)));
        }
        if let Some(&nv) = dst.and_then(|d| new_vals.get(&d)) {
            incoming.push((end, nv));
        }
    }
}
