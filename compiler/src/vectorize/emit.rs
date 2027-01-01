// SPDX-License-Identifier: MPL-2.0
//! Builds the vector loop of a `Plan` in front of the scalar loop. The scalar loop stays as it
//! is and finishes what the vector loop does not cover.

use crate::fir::{BinOp, BlockId, CmpOp, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::vectorize::build::{Em, Shape};
use crate::fx::HashMap;
use crate::simd::SimdKind;
use crate::vectorize::exit::{leave_mid_loop, rejoin_scalar, values_after, Exit};
use crate::vectorize::linear::{self, lane_type, Start};
use crate::vectorize::{wide, Cls, Plan, Step};
use crate::vectorize::alias::guard_overlaps;
use crate::vectorize::guard::{failed, forbidden_bits, sign_of, sum_bound, top_bit_somewhere, SumBound};
use crate::vectorize::ops::{pair_kind, shift_add_kinds, LaneOp};

/// How many chunks the vector loop runs, and how many elements that is.
pub(crate) struct Trip {
    pub chunks: Val,
    pub covered: Val,
}

/// The loop tests of the scalar loop, once for the whole vector loop: it stops at least one
/// element before the first test that would end the loop.
fn trip_count(em: &mut Em, plan: &Plan) -> Option<Trip> {
    let shift = em.shape.elements(plan.ebits).trailing_zeros() as i128;
    let mut lim: Option<Val> = None;
    for t in &plan.tests {
        let n = em.mat(plan, t.n)?;
        let thr_k = plan.s + t.e - if t.r { 1 } else { 0 };
        let thr = em.make_const(t.ty, thr_k);
        let cond = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Gt, ty: t.ty, a: n, b: thr });
        let dn = em.op(t.ty, Op::Bin(BinOp::Sub, n, thr));
        let d = em.widen(dn, t.ty);
        lim = Some(match lim {
            None => d,
            Some(l) => {
                let lt = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: d, b: l });
                em.op(FTy::U64, Op::Select { cond: lt, a: d, b: l })
            }
        });
        em.require(cond);
    }
    let lim = lim?;
    let one = em.make_const(FTy::U64, 1);
    let lm1 = em.op(FTy::U64, Op::Bin(BinOp::Sub, lim, one));
    let sh = em.make_const(FTy::U64, shift);
    let chunks = em.op(FTy::U64, Op::Bin(BinOp::Shr, lm1, sh));
    if !em.shape.is_wide() {
        let zero = em.make_const(FTy::U64, 0);
        let nz = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Ne, ty: FTy::U64, a: chunks, b: zero });
        em.require(nz);
    } else {
        wide::enter(em, chunks);
    }
    let covered = em.op(FTy::U64, Op::Bin(BinOp::Shl, chunks, sh));
    Some(Trip { chunks, covered })
}

/// What the loop body needs from in front of the loop.
struct Setup {
    /// The first address of every key.
    first: Vec<Val>,
    splats: HashMap<Val, Val>,
    /// For every entry of `plan.linear`.
    starts: Vec<Start>,
    sums: Vec<Option<SumBound>>,
    acc_inits: Vec<Val>,
    acc_idents: Vec<Val>,
    /// Checks and stores: leave the loop in front of a chunk that fails, before it stores.
    mid_exit: bool,
}

fn splats(em: &mut Em, plan: &Plan) -> Option<HashMap<Val, Val>> {
    let mut splats: HashMap<Val, Val> = HashMap::default();
    let mut wanted: Vec<Val> = Vec::new();
    for st in &plan.steps {
        match st {
            Step::Bin { a, b, op, .. } => {
                wanted.push(*a);
                if matches!(op, LaneOp::Pair(_)) {
                    wanted.push(*b);
                }
            }
            Step::Store { val, .. } => wanted.push(*val),
            _ => {}
        }
    }
    for v in wanted {
        let c = plan.rep.get(&v).copied().unwrap_or(v);
        let changes = plan.cls.get(&c) == Some(&Cls::Vec) || plan.linear.iter().any(|l| l.val == c);
        if !changes && !splats.contains_key(&c) {
            let s = em.splat(plan, c)?;
            splats.insert(c, s);
        }
    }
    Some(splats)
}

fn setup(em: &mut Em, plan: &Plan, covered: Val) -> Option<Setup> {
    let mid_exit = plan.guarded() && !plan.store_keys.is_empty();
    // The last tests, so that no vector is made before the loop is certain to run.
    let first = guard_overlaps(em, plan, covered, !mid_exit)?;
    let mut sums: Vec<Option<SumBound>> = Vec::new();
    for a in &plan.accs {
        sums.push(match a.checked {
            true => {
                let init = em.mat(plan, a.init)?;
                Some(sum_bound(em, a.ty, plan.ebits, covered, init))
            }
            false => None,
        });
    }
    let splats = splats(em, plan)?;
    let starts = plan.linear.iter().map(|&l| linear::start(em, plan, l)).collect::<Option<Vec<_>>>()?;
    let mut acc_inits: Vec<Val> = Vec::new();
    let mut acc_idents: Vec<Val> = Vec::new();
    for a in &plan.accs {
        acc_inits.push(em.lane_vec(plan, a.init, a.ty, a.op)?);
        acc_idents.push(em.ident_vec(a.op));
    }
    Some(Setup { first, splats, starts, sums, acc_inits, acc_idents, mid_exit })
}

/// The collected bits of the checks, see `vectorize/guard.rs`.
#[derive(Clone)]
struct Masks {
    overflow: Option<Val>,
    ranges: Vec<Option<Val>>,
}

fn collect(em: &mut Em, mask: &mut Option<Val>, bits: Val) {
    *mask = Some(match *mask {
        None => bits,
        Some(m) => em.vector(SimdKind::Or, m, bits),
    });
}

fn masks_failed(em: &mut Em, plan: &Plan, s: &Setup, masks: &Masks) -> Val {
    let mut hits: Vec<Val> = Vec::new();
    if let Some(m) = masks.overflow {
        hits.push(top_bit_somewhere(em, m, plan.ebits));
    }
    for (m, sum) in masks.ranges.iter().zip(&s.sums) {
        if let (Some(m), Some(sum)) = (m, sum) {
            hits.push(forbidden_bits(em, *m, sum.outside));
        }
    }
    failed(em, &hits)
}

/// The phis at the top of the vector loop.
pub(crate) struct Heads {
    ptrs: Vec<Val>,
    linear: Vec<Val>,
    pub accs: Vec<Vec<Val>>,
}

/// One chunk of the vector loop as far as it is computed.
struct Chunk {
    vmap: HashMap<(Val, u32), Val>,
    /// The vector last loaded from or stored to `(key, j)`.
    known: HashMap<(usize, u32), Val>,
    acc_next: Vec<Vec<Val>>,
    /// Stores that wait for the checks of the chunk: `(key, j, pointer, value)`.
    held: Vec<(usize, u32, Val, Val)>,
    masks: Masks,
    forward: bool,
}

impl Chunk {
    fn step(&mut self, em: &mut Em, plan: &Plan, s: &Setup, heads: &Heads, st: &Step, j: u32) -> Option<()> {
        let get = |vmap: &HashMap<(Val, u32), Val>, v: Val| operand(vmap, &s.splats, plan, v, j);
        match st {
            Step::Load { dst, key } => {
                let v = match self.known.get(&(*key, j)) {
                    Some(&v) => v,
                    None => {
                        let ptr = em.vector_at(heads.ptrs[*key], j);
                        let v = em.load(ptr);
                        if self.forward {
                            self.known.insert((*key, j), v);
                        }
                        v
                    }
                };
                self.vmap.insert((*dst, j), v);
            }
            Step::Bin { dst, op, a, b } => {
                let va = get(&self.vmap, *a)?;
                let v = match op {
                    LaneOp::Pair(kind) => {
                        let vb = get(&self.vmap, *b)?;
                        em.vector(*kind, va, vb)
                    }
                    LaneOp::Shift(kind, k) => em.simd(*kind, vec![va], *k, em.shape.vector()),
                    LaneOp::ShiftAdd(k) => {
                        let (shl, add) = shift_add_kinds(plan.ebits);
                        let scaled = em.simd(shl, vec![va], *k, em.shape.vector());
                        em.vector(add, scaled, va)
                    }
                };
                self.vmap.insert((*dst, j), v);
            }
            Step::Overflow { kind, a, b, r } => {
                let (va, vb, vr) = (get(&self.vmap, *a)?, get(&self.vmap, *b)?, get(&self.vmap, *r)?);
                let signs = (sign_of(plan, *a), sign_of(plan, *b));
                let bits = kind.bits(em, va, vb, vr, signs);
                collect(em, &mut self.masks.overflow, bits);
            }
            Step::Bounded { acc, x } => {
                let vx = get(&self.vmap, *x)?;
                let moved = match s.sums[*acc].as_ref()?.bias {
                    Some(bias) => em.vector(pair_kind(BinOp::Add, plan.accs[*acc].ty)?, vx, bias),
                    None => vx,
                };
                collect(em, &mut self.masks.ranges[*acc], moved);
            }
            Step::Store { key, val } => {
                let ptr = em.vector_at(heads.ptrs[*key], j);
                let v = get(&self.vmap, *val)?;
                self.store(em, plan, s, (*key, j, ptr, v));
            }
            Step::AccUpd { acc, x } => {
                let vx = get(&self.vmap, *x)?;
                let kind = pair_kind(plan.accs[*acc].op, plan.accs[*acc].ty)?;
                let n = em.vector(kind, heads.accs[*acc][j as usize], vx);
                self.acc_next[*acc].push(n);
            }
        }
        Some(())
    }

    /// All vectors of the linear values, and the first ones of the next chunk.
    fn linear(&mut self, em: &mut Em, plan: &Plan, s: &Setup, heads: &Heads) -> Option<Vec<Val>> {
        let add = pair_kind(BinOp::Add, lane_type(plan.ebits))?;
        let mut next = Vec::new();
        for ((l, start), &head) in plan.linear.iter().zip(&s.starts).zip(&heads.linear) {
            let mut v = head;
            for j in 0..em.shape.unroll {
                self.vmap.insert((l.val, j), v);
                v = em.vector(add, v, start.step);
            }
            next.push(v);
        }
        Some(next)
    }

    fn store(&mut self, em: &mut Em, plan: &Plan, s: &Setup, (key, j, ptr, v): (usize, u32, Val, Val)) {
        if self.forward {
            // Where two keys may be the same memory, a store makes the other one's copy stale.
            if !s.mid_exit {
                let e = plan.keys[key].e;
                self.known.retain(|&(k, kj), _| kj != j || k == key || plan.keys[k].e != e);
            }
            self.known.insert((key, j), v);
        }
        if s.mid_exit {
            self.held.retain(|h| (h.0, h.1) != (key, j));
            self.held.push((key, j, ptr, v));
        } else {
            em.store(ptr, v);
        }
    }
}

pub(crate) fn phi(dst: Val, ty: FTy, incoming: Vec<(BlockId, Val)>) -> Inst {
    Inst::new(Some(dst), ty, Op::Phi { incoming })
}

fn vector_loop(em: &mut Em, plan: &Plan, s: &Setup, trip: &Trip) -> Option<Exit> {
    // Without stores a failed check needs no way out of the loop: the whole loop runs again as
    // scalar code, so the checks are read once, behind it.
    let replay = plan.guarded() && !s.mid_exit;
    let mut zero_masks = Masks { overflow: None, ranges: vec![None; plan.accs.len()] };
    let vector = em.shape.vector();
    let mut zero = None;
    if replay {
        zero = Some(em.zero());
        let has_overflow = plan.steps.iter().any(|st| matches!(st, Step::Overflow { .. }));
        zero_masks.overflow = has_overflow.then(|| em.f.new_val_pub(vector));
        zero_masks.ranges = s.sums.iter().map(|sum| sum.as_ref().map(|_| em.f.new_val_pub(vector))).collect();
    }
    let pre = em.cur;
    let vl = em.f.add_block();
    em.jump(vl);
    em.cur = vl;
    let cnt = em.f.new_val_pub(FTy::U64);
    let heads = Heads {
        ptrs: plan.keys.iter().map(|_| em.f.new_val_pub(FTy::Ptr)).collect(),
        linear: plan.linear.iter().map(|_| em.f.new_val_pub(vector)).collect(),
        accs: plan.accs.iter().map(|_| (0..em.shape.unroll).map(|_| em.f.new_val_pub(vector)).collect()).collect(),
    };
    let forward = s.mid_exit || std::env::var_os("FIRN_NO_VEC_FORWARD").is_none();
    let mut chunk = Chunk {
        vmap: HashMap::default(),
        known: HashMap::default(),
        acc_next: vec![Vec::new(); plan.accs.len()],
        held: Vec::new(),
        masks: zero_masks.clone(),
        forward,
    };
    let linear_next = chunk.linear(em, plan, s, &heads)?;
    for j in 0..em.shape.unroll {
        for st in &plan.steps {
            chunk.step(em, plan, s, &heads, st, j)?;
        }
    }
    let mut bail = None;
    if s.mid_exit {
        let bad = masks_failed(em, plan, s, &chunk.masks);
        let (out, go) = (em.f.add_block(), em.f.add_block());
        em.branch(bad, out, go);
        bail = Some(out);
        em.cur = go;
        for &(_, _, ptr, v) in &chunk.held {
            em.store(ptr, v);
        }
    }
    let size = i128::from(em.shape.elements(plan.ebits));
    let mut pnext: Vec<Val> = Vec::new();
    for (i, k) in plan.keys.iter().enumerate() {
        let o = em.make_const(FTy::I64, size * k.e as i128);
        pnext.push(em.op(FTy::Ptr, Op::PtrAdd { base: heads.ptrs[i], off: o }));
    }
    let one = em.make_const(FTy::U64, 1);
    let cnt_next = em.op(FTy::U64, Op::Bin(BinOp::Sub, cnt, one));
    let z = em.make_const(FTy::U64, 0);
    let again = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Ne, ty: FTy::U64, a: cnt_next, b: z });
    let latch = em.cur;
    let vx = em.f.add_block();
    em.f.blocks[latch as usize].term = Term::BrCond { cond: again, then_bb: vl, else_bb: vx };

    let mut phis = vec![phi(cnt, FTy::U64, vec![(pre, trip.chunks), (latch, cnt_next)])];
    for (i, &p) in heads.ptrs.iter().enumerate() {
        phis.push(phi(p, FTy::Ptr, vec![(pre, s.first[i]), (latch, pnext[i])]));
    }
    for (ai, ps) in heads.accs.iter().enumerate() {
        for (j, &p) in ps.iter().enumerate() {
            let init = if j == 0 { s.acc_inits[ai] } else { s.acc_idents[ai] };
            phis.push(phi(p, vector, vec![(pre, init), (latch, chunk.acc_next[ai][j])]));
        }
    }
    for ((&p, start), &n) in heads.linear.iter().zip(&s.starts).zip(&linear_next) {
        phis.push(phi(p, vector, vec![(pre, start.first), (latch, n)]));
    }
    if let Some(z) = zero {
        let next = &chunk.masks;
        let firsts = zero_masks.overflow.iter().chain(zero_masks.ranges.iter().flatten());
        let lasts = next.overflow.iter().chain(next.ranges.iter().flatten());
        for (&p, &n) in firsts.zip(lasts) {
            phis.push(phi(p, vector, vec![(pre, z), (latch, n)]));
        }
    }
    let body = std::mem::take(&mut em.f.blocks[vl as usize].insts);
    em.f.blocks[vl as usize].insts = phis.into_iter().chain(body).collect();

    em.cur = vx;
    if let Some(out) = bail {
        let exit = leave_mid_loop(em, plan, trip, (out, latch), cnt, &heads, chunk.acc_next);
        return Some(Exit { accs: behind(em, plan, exit.accs)?, ..exit });
    }
    let bad = replay.then(|| masks_failed(em, plan, s, &chunk.masks));
    let accs = behind(em, plan, chunk.acc_next)?;
    if let Some(bad) = bad {
        let no = em.op(FTy::Bool, Op::Un(UnOp::Not, bad));
        em.require(no);
    }
    Some(Exit { covered: trip.covered, accs })
}

fn behind(em: &mut Em, plan: &Plan, accs: Vec<Vec<Val>>) -> Option<Vec<Vec<Val>>> {
    if !em.shape.is_wide() {
        return Some(accs);
    }
    wide::leave(em, plan, accs)
}

fn build(em: &mut Em, plan: &Plan) -> Option<()> {
    let trip = trip_count(em, plan)?;
    let s = setup(em, plan, trip.covered)?;
    let exit = vector_loop(em, plan, &s, &trip)?;
    let new_vals = values_after(em, plan, &exit)?;
    rejoin_scalar(em, plan, &new_vals);
    Some(())
}

/// The loop on 128-bit vectors, and in front of it one on 256-bit vectors where that pays off.
pub(crate) fn apply(f: &mut Func, plan: &Plan) -> bool {
    let Some(narrow) = build_loop(f, plan, wide::narrow_shape(plan), plan.h as BlockId) else { return false };
    let wide = wide::shape(plan).and_then(|shape| build_loop(f, plan, shape, narrow));
    f.blocks[plan.p].term = Term::Br(wide.unwrap_or(narrow));
    true
}

/// Its first block. `fail` is where the loop goes when one of its tests does not hold.
fn build_loop(f: &mut Func, plan: &Plan, shape: Shape, fail: BlockId) -> Option<BlockId> {
    let (blocks, values) = (f.blocks.len(), f.val_types.len());
    let first = f.add_block();
    let built = build(&mut Em::new(f, first, plan.h as BlockId, fail, shape), plan);
    if built.is_none() {
        f.blocks.truncate(blocks);
        f.val_types.truncate(values);
    }
    built.map(|()| first)
}

fn operand(
    vmap: &HashMap<(Val, u32), Val>,
    splats: &HashMap<Val, Val>,
    plan: &Plan,
    v: Val,
    j: u32,
) -> Option<Val> {
    let c = plan.rep.get(&v).copied().unwrap_or(v);
    if let Some(&x) = vmap.get(&(v, j)) {
        return Some(x);
    }
    splats.get(&c).copied()
}
