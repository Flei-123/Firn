// SPDX-License-Identifier: MPL-2.0
//! Builds the vector loop of a `Plan` in front of the scalar loop. The scalar loop stays as it
//! is and finishes what the vector loop does not cover.

use crate::fir::{BinOp, BlockId, CmpOp, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;
use crate::simd::SimdKind;
use crate::vectorize::{Cls, Plan, Step, UNROLL};
use crate::vectorize_alias::guard_overlaps;
use crate::vectorize_guard::{failed, sum_bound, top_bits, SumBound};
use crate::vectorize_ops::{pair_kind, shift_add_kinds, LaneOp};

pub(crate) struct Em<'a> {
    pub f: &'a mut Func,
    pub cur: BlockId,
    memo: HashMap<Val, Val>,
    fails: Vec<BlockId>,
    pub h: BlockId,
}

impl<'a> Em<'a> {
    pub(crate) fn op(&mut self, ty: FTy, op: Op) -> Val {
        self.f.push(self.cur, ty, op)
    }

    pub(crate) fn make_const(&mut self, ty: FTy, k: i128) -> Val {
        self.op(ty, Op::Const(k))
    }

    pub(crate) fn simd(&mut self, kind: SimdKind, args: Vec<Val>, imm: u8, ty: FTy) -> Val {
        self.op(ty, Op::Simd { kind, args, imm })
    }

    pub(crate) fn vector(&mut self, kind: SimdKind, a: Val, b: Val) -> Val {
        self.simd(kind, vec![a, b], 0, FTy::V128)
    }

    /// Sign- or zero-extends a scalar to 64 bits, as its type says.
    pub(crate) fn widen(&mut self, x: Val, from: FTy) -> Val {
        if from == FTy::U64 {
            return x;
        }
        self.op(FTy::U64, Op::Cast { src: x, from })
    }

    pub(crate) fn branch(&mut self, cond: Val, then_bb: BlockId, else_bb: BlockId) {
        self.f.blocks[self.cur as usize].term = Term::BrCond { cond, then_bb, else_bb };
        if else_bb == self.h || then_bb == self.h {
            self.fails.push(self.cur);
        }
    }

    /// Goes on where `cond` holds, and to the untouched scalar loop where it does not.
    pub(crate) fn require(&mut self, cond: Val) {
        let next = self.f.add_block();
        let h = self.h;
        self.branch(cond, next, h);
        self.cur = next;
    }

    fn jump(&mut self, to: BlockId) {
        self.f.blocks[self.cur as usize].term = Term::Br(to);
    }

    pub(crate) fn mat(&mut self, plan: &Plan, v: Val) -> Option<Val> {
        let c = plan.rep.get(&v).copied().unwrap_or(v);
        if let Some(&m) = self.memo.get(&c) {
            return Some(m);
        }
        let (pos, ii) = match plan.defs.get(&c) {
            Some(&d) => d,
            None => return Some(c),
        };
        let inst: Inst = self.f.blocks[plan.chain[pos]].insts[ii].clone();
        let out = match &inst.op {
            Op::Const(k) => self.make_const(inst.ty, *k),
            Op::Load { addr } => {
                let a = self.mat(plan, *addr)?;
                self.op(inst.ty, Op::Load { addr: a })
            }
            Op::PtrAdd { base, off } => {
                let b = self.mat(plan, *base)?;
                let o = self.mat(plan, *off)?;
                self.op(inst.ty, Op::PtrAdd { base: b, off: o })
            }
            Op::Bin(op, a, b) => {
                let x = self.mat(plan, *a)?;
                let y = self.mat(plan, *b)?;
                self.op(inst.ty, Op::Bin(*op, x, y))
            }
            Op::Cast { src, from } => {
                let x = self.mat(plan, *src)?;
                self.op(inst.ty, Op::Cast { src: x, from: *from })
            }
            _ => return None,
        };
        self.memo.insert(c, out);
        Some(out)
    }

    fn splat(&mut self, plan: &Plan, v: Val) -> Option<Val> {
        let c = plan.rep.get(&v).copied().unwrap_or(v);
        let lane = if let Some(k) = plan.consts.get(&c) {
            let word = (*k as u64 & lane_mask(plan.ebits)).wrapping_mul(lane_copies(plan.ebits));
            self.make_const(FTy::U64, word as i128)
        } else {
            let x = self.mat(plan, c)?;
            let word = self.lane_word(x);
            self.copy_to_lanes(word, plan.ebits)
        };
        Some(self.simd(SimdKind::FromU64, vec![lane, lane], 0, FTy::V128))
    }

    /// The bits of a scalar in a `u64`; whatever is above its width does not count.
    fn lane_word(&mut self, x: Val) -> Val {
        let (x, ty) = match self.f.val_ty(x) {
            FTy::F64 => (self.op(FTy::U64, Op::Un(UnOp::Bits, x)), FTy::U64),
            FTy::F32 => (self.op(FTy::U32, Op::Un(UnOp::Bits, x)), FTy::U32),
            ty => (x, ty),
        };
        self.widen(x, ty)
    }

    pub(crate) fn copy_to_lanes(&mut self, word: Val, ebits: u32) -> Val {
        if ebits == 64 {
            return word;
        }
        let mask = self.make_const(FTy::U64, lane_mask(ebits) as i128);
        let low = self.op(FTy::U64, Op::Bin(BinOp::And, word, mask));
        let copies = self.make_const(FTy::U64, lane_copies(ebits) as i128);
        self.op(FTy::U64, Op::Bin(BinOp::Mul, low, copies))
    }

    fn lane_vec(&mut self, plan: &Plan, init: Val, ty: FTy, op: BinOp) -> Option<Val> {
        let ident: u64 = if op == BinOp::And { u64::MAX } else { 0 };
        let x = self.mat(plan, init)?;
        let u = self.widen(x, ty);
        if plan.ebits == 32 {
            let mask = self.make_const(FTy::U64, 0xffff_ffff);
            let lo = self.op(FTy::U64, Op::Bin(BinOp::And, u, mask));
            let hi_c = self.make_const(FTy::U64, (ident & 0xffff_ffff_0000_0000) as i128);
            let first = self.op(FTy::U64, Op::Bin(BinOp::Or, lo, hi_c));
            let rest = self.make_const(FTy::U64, ident as i128);
            Some(self.simd(SimdKind::FromU64, vec![first, rest], 0, FTy::V128))
        } else {
            let rest = self.make_const(FTy::U64, ident as i128);
            Some(self.simd(SimdKind::FromU64, vec![u, rest], 0, FTy::V128))
        }
    }

    fn ident_vec(&mut self, op: BinOp) -> Val {
        if op == BinOp::And {
            let m = self.make_const(FTy::U64, u64::MAX as i128);
            self.simd(SimdKind::FromU64, vec![m, m], 0, FTy::V128)
        } else {
            self.simd(SimdKind::Zero, vec![], 0, FTy::V128)
        }
    }

    fn store(&mut self, ptr: Val, v: Val) {
        let loc = self.f.loc_stamp;
        self.f.blocks[self.cur as usize].insts.push(Inst {
            dst: None,
            ty: FTy::Void,
            op: Op::Simd { kind: SimdKind::Store, args: vec![ptr, v], imm: 0 },
            loc,
        });
    }

    /// `ptr + j * 16`, the address of the `j`th vector of a chunk.
    fn vector_at(&mut self, ptr: Val, j: u32) -> Val {
        if j == 0 {
            return ptr;
        }
        let o = self.make_const(FTy::I64, i128::from(j * 16));
        self.op(FTy::Ptr, Op::PtrAdd { base: ptr, off: o })
    }
}

fn lane_mask(ebits: u32) -> u64 {
    u64::MAX >> (64 - ebits)
}

/// A one in the lowest bit of every lane: times a lane value it fills all lanes with that value.
fn lane_copies(ebits: u32) -> u64 {
    u64::MAX / lane_mask(ebits)
}

/// How many chunks the vector loop runs, and how many elements that is.
struct Trip {
    chunks: Val,
    covered: Val,
}

/// The loop tests of the scalar loop, once for the whole vector loop: it stops at least one
/// element before the first test that would end the loop.
fn trip_count(em: &mut Em, plan: &Plan) -> Option<Trip> {
    let lanes = 128 / plan.ebits;
    let shift = (lanes * UNROLL).trailing_zeros() as i128;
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
    let zero = em.make_const(FTy::U64, 0);
    let nz = em.op(FTy::Bool, Op::Cmp { op: CmpOp::Ne, ty: FTy::U64, a: chunks, b: zero });
    em.require(nz);
    let covered = em.op(FTy::U64, Op::Bin(BinOp::Shl, chunks, sh));
    Some(Trip { chunks, covered })
}

/// What the loop body needs from in front of the loop.
struct Setup {
    /// The first address of every key.
    first: Vec<Val>,
    splats: HashMap<Val, Val>,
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
        if plan.cls.get(&c) != Some(&Cls::Vec) && !splats.contains_key(&c) {
            let s = em.splat(plan, c)?;
            splats.insert(c, s);
        }
    }
    Some(splats)
}

fn setup(em: &mut Em, plan: &Plan, covered: Val) -> Option<Setup> {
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
    let mid_exit = plan.guarded() && !plan.store_keys.is_empty();
    let first = guard_overlaps(em, plan, covered, !mid_exit)?;
    let splats = splats(em, plan)?;
    let mut acc_inits: Vec<Val> = Vec::new();
    let mut acc_idents: Vec<Val> = Vec::new();
    for a in &plan.accs {
        acc_inits.push(em.lane_vec(plan, a.init, a.ty, a.op)?);
        acc_idents.push(em.ident_vec(a.op));
    }
    Some(Setup { first, splats, sums, acc_inits, acc_idents, mid_exit })
}

/// The collected bits of the checks, see `vectorize_guard`.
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
    let mut pairs: Vec<(Val, Val)> = Vec::new();
    if let Some(m) = masks.overflow {
        let top = em.make_const(FTy::U64, i128::from(top_bits(plan.ebits)));
        pairs.push((m, top));
    }
    for (m, sum) in masks.ranges.iter().zip(&s.sums) {
        if let (Some(m), Some(sum)) = (m, sum) {
            pairs.push((*m, sum.outside));
        }
    }
    failed(em, &pairs)
}

/// The phis at the top of the vector loop.
struct Heads {
    ptrs: Vec<Val>,
    accs: Vec<Vec<Val>>,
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
                        let v = em.simd(SimdKind::Load, vec![ptr], 0, FTy::V128);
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
                    LaneOp::Shift(kind, k) => em.simd(*kind, vec![va], *k, FTy::V128),
                    LaneOp::ShiftAdd(k) => {
                        let (shl, add) = shift_add_kinds(plan.ebits);
                        let scaled = em.simd(shl, vec![va], *k, FTy::V128);
                        em.vector(add, scaled, va)
                    }
                };
                self.vmap.insert((*dst, j), v);
            }
            Step::Overflow { kind, a, b, r } => {
                let (va, vb, vr) = (get(&self.vmap, *a)?, get(&self.vmap, *b)?, get(&self.vmap, *r)?);
                let bits = kind.bits(em, va, vb, vr);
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

/// What the vector loop leaves behind: `cur` is the block behind it.
struct Exit {
    covered: Val,
    accs: Vec<Vec<Val>>,
}

fn phi(dst: Val, ty: FTy, incoming: Vec<(BlockId, Val)>) -> Inst {
    Inst::new(Some(dst), ty, Op::Phi { incoming })
}

fn vector_loop(em: &mut Em, plan: &Plan, s: &Setup, trip: &Trip) -> Option<Exit> {
    // Without stores a failed check needs no way out of the loop: the whole loop runs again as
    // scalar code, so the checks are read once, behind it.
    let replay = plan.guarded() && !s.mid_exit;
    let mut zero_masks = Masks { overflow: None, ranges: vec![None; plan.accs.len()] };
    let mut zero = None;
    if replay {
        let z = em.simd(SimdKind::Zero, vec![], 0, FTy::V128);
        zero = Some(z);
        let has_overflow = plan.steps.iter().any(|st| matches!(st, Step::Overflow { .. }));
        zero_masks.overflow = has_overflow.then(|| em.f.new_val_pub(FTy::V128));
        zero_masks.ranges = s.sums.iter().map(|sum| sum.as_ref().map(|_| em.f.new_val_pub(FTy::V128))).collect();
    }
    let pre = em.cur;
    let vl = em.f.add_block();
    em.jump(vl);
    em.cur = vl;
    let cnt = em.f.new_val_pub(FTy::U64);
    let heads = Heads {
        ptrs: plan.keys.iter().map(|_| em.f.new_val_pub(FTy::Ptr)).collect(),
        accs: plan.accs.iter().map(|_| (0..UNROLL).map(|_| em.f.new_val_pub(FTy::V128)).collect()).collect(),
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
    for j in 0..UNROLL {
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
    let size = i128::from(128 / plan.ebits * UNROLL);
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
            phis.push(phi(p, FTy::V128, vec![(pre, init), (latch, chunk.acc_next[ai][j])]));
        }
    }
    if let Some(z) = zero {
        let next = &chunk.masks;
        let firsts = zero_masks.overflow.iter().chain(zero_masks.ranges.iter().flatten());
        let lasts = next.overflow.iter().chain(next.ranges.iter().flatten());
        for (&p, &n) in firsts.zip(lasts) {
            phis.push(phi(p, FTy::V128, vec![(pre, z), (latch, n)]));
        }
    }
    let body = std::mem::take(&mut em.f.blocks[vl as usize].insts);
    em.f.blocks[vl as usize].insts = phis.into_iter().chain(body).collect();

    em.cur = vx;
    let exit = match bail {
        Some(out) => leave_mid_loop(em, plan, trip, (out, latch), cnt, &heads, chunk.acc_next),
        None => {
            if replay {
                let bad = masks_failed(em, plan, s, &chunk.masks);
                let no = em.op(FTy::Bool, Op::Un(UnOp::Not, bad));
                em.require(no);
            }
            Exit { covered: trip.covered, accs: chunk.acc_next }
        }
    };
    Some(exit)
}

/// Joins the regular end of the vector loop with the bail out in front of a failing chunk.
fn leave_mid_loop(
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
    let shift = (128 / plan.ebits * UNROLL).trailing_zeros();
    let sh = em.make_const(FTy::U64, i128::from(shift));
    let done = em.op(FTy::U64, Op::Bin(BinOp::Shl, done, sh));
    em.jump(join);
    em.cur = join;
    let covered = em.f.new_val_pub(FTy::U64);
    let mut phis = vec![phi(covered, FTy::U64, vec![(latch, trip.covered), (out, done)])];
    let mut accs = Vec::new();
    for (ai, nexts) in acc_next.iter().enumerate() {
        let mut joined = Vec::new();
        for (j, &n) in nexts.iter().enumerate() {
            let p = em.f.new_val_pub(FTy::V128);
            phis.push(phi(p, FTy::V128, vec![(latch, n), (out, heads.accs[ai][j])]));
            joined.push(p);
        }
        accs.push(joined);
    }
    em.f.blocks[join as usize].insts = phis;
    Exit { covered, accs }
}

/// The values of the loop phis behind the vector loop.
fn values_after(em: &mut Em, plan: &Plan, exit: &Exit) -> Option<HashMap<Val, Val>> {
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
/// the values behind the vector loop from its end.
fn rejoin_scalar(em: &mut Em, plan: &Plan, new_vals: &HashMap<Val, Val>) {
    let end = em.cur;
    em.jump(em.h);
    let mut fails = std::mem::take(&mut em.fails);
    fails.sort();
    fails.dedup();
    let p = plan.p as BlockId;
    for i in &mut em.f.blocks[plan.h].insts {
        let dst = i.dst;
        let Op::Phi { incoming } = &mut i.op else { continue };
        let Some(pos) = incoming.iter().position(|(bb, _)| *bb == p) else { continue };
        let (_, init) = incoming.remove(pos);
        incoming.extend(fails.iter().map(|&fb| (fb, init)));
        if let Some(&nv) = dst.and_then(|d| new_vals.get(&d)) {
            incoming.push((end, nv));
        }
    }
}

fn build(em: &mut Em, plan: &Plan) -> Option<()> {
    let trip = trip_count(em, plan)?;
    let s = setup(em, plan, trip.covered)?;
    let exit = vector_loop(em, plan, &s, &trip)?;
    let new_vals = values_after(em, plan, &exit)?;
    rejoin_scalar(em, plan, &new_vals);
    Some(())
}

pub(crate) fn apply(f: &mut Func, plan: &Plan) -> bool {
    let nb_before = f.blocks.len();
    let nv_before = f.val_types.len();
    let h = plan.h as BlockId;
    let first = f.add_block();
    let mut em = Em { f, cur: first, memo: HashMap::default(), fails: Vec::new(), h };
    let built = build(&mut em, plan).is_some();
    if !built {
        f.blocks.truncate(nb_before);
        f.val_types.truncate(nv_before);
    }
    f.blocks[plan.p].term = Term::Br(if built { first } else { h });
    built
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
