// SPDX-License-Identifier: MPL-2.0
//! Writes the FIR in front of the scalar loop: block by block, with the scalar values of the loop
//! rebuilt there and spread over the lanes.

use crate::fir::{BinOp, BlockId, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;
use crate::simd::SimdKind;
use crate::vectorize::Plan;

/// How wide the vectors of a loop are, and how many of them one pass handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shape {
    pub bits: u32,
    pub unroll: u32,
}

impl Shape {
    pub(crate) const SSE2: Shape = Shape { bits: 128, unroll: 2 };

    pub(crate) fn vector(self) -> FTy {
        if self.bits == 256 { FTy::V256 } else { FTy::V128 }
    }

    /// Elements per pass.
    pub(crate) fn elements(self, ebits: u32) -> u32 {
        self.bits / ebits * self.unroll
    }

    fn is_wide(self) -> bool {
        self.bits == 256
    }
}

pub(crate) struct Em<'a> {
    pub f: &'a mut Func,
    pub cur: BlockId,
    memo: HashMap<Val, Val>,
    /// Blocks that leave for the scalar loop with its values untouched.
    pub fails: Vec<BlockId>,
    pub h: BlockId,
    /// Where a failed test goes: the scalar loop, or the narrower loop in front of it.
    pub fail: BlockId,
    pub shape: Shape,
}

impl<'a> Em<'a> {
    pub(crate) fn new(f: &'a mut Func, cur: BlockId, h: BlockId, fail: BlockId, shape: Shape) -> Self {
        Em { f, cur, memo: HashMap::default(), fails: Vec::new(), h, fail, shape }
    }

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
        self.simd(kind, vec![a, b], 0, self.shape.vector())
    }

    pub(crate) fn load(&mut self, ptr: Val) -> Val {
        let kind = if self.shape.is_wide() { SimdKind::LoadWide } else { SimdKind::Load };
        self.simd(kind, vec![ptr], 0, self.shape.vector())
    }

    pub(crate) fn zero(&mut self) -> Val {
        self.simd(SimdKind::Zero, vec![], 0, self.shape.vector())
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
        let fail = self.fail;
        self.branch(cond, next, fail);
        self.cur = next;
    }

    pub(crate) fn jump(&mut self, to: BlockId) {
        self.f.blocks[self.cur as usize].term = Term::Br(to);
    }

    /// The value of `v` in the first iteration, computed in front of the loop.
    pub(crate) fn mat(&mut self, plan: &Plan, v: Val) -> Option<Val> {
        let c = plan.rep.get(&v).copied().unwrap_or(v);
        if let Some(&m) = self.memo.get(&c) {
            return Some(m);
        }
        if let Some(iv) = plan.ivs.iter().find(|iv| iv.phi == c) {
            return self.mat(plan, iv.init);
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

    pub(crate) fn splat(&mut self, plan: &Plan, v: Val) -> Option<Val> {
        let c = plan.rep.get(&v).copied().unwrap_or(v);
        if let Some(k) = plan.consts.get(&c) {
            return Some(self.splat_const(*k as u64, plan.ebits));
        }
        let x = self.mat(plan, c)?;
        let word = self.lane_word(x);
        let lane = self.copy_to_lanes(word, plan.ebits);
        Some(self.splat_word(lane))
    }

    pub(crate) fn splat_const(&mut self, k: u64, ebits: u32) -> Val {
        let word = (k & lane_mask(ebits)).wrapping_mul(lane_copies(ebits));
        let word = self.make_const(FTy::U64, i128::from(word));
        self.splat_word(word)
    }

    pub(crate) fn splat_word(&mut self, word: Val) -> Val {
        self.simd(SimdKind::FromU64, vec![word, word], 0, self.shape.vector())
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

    pub(crate) fn lane_vec(&mut self, plan: &Plan, init: Val, ty: FTy, op: BinOp) -> Option<Val> {
        let ident: u64 = if op == BinOp::And { u64::MAX } else { 0 };
        let x = self.mat(plan, init)?;
        let u = self.widen(x, ty);
        if self.shape.is_wide() {
            return self.lowest_lane(u, plan.ebits, ident);
        }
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

    fn lowest_lane(&mut self, word: Val, ebits: u32, ident: u64) -> Option<Val> {
        if ident != 0 {
            return None;
        }
        let mask = self.make_const(FTy::U64, i128::from(lane_mask(ebits)));
        let low = self.op(FTy::U64, Op::Bin(BinOp::And, word, mask));
        Some(self.simd(SimdKind::LowU64, vec![low], 0, self.shape.vector()))
    }

    pub(crate) fn ident_vec(&mut self, op: BinOp) -> Val {
        if op == BinOp::And {
            let m = self.make_const(FTy::U64, u64::MAX as i128);
            self.splat_word(m)
        } else {
            self.zero()
        }
    }

    pub(crate) fn store(&mut self, ptr: Val, v: Val) {
        let kind = if self.shape.is_wide() { SimdKind::StoreWide } else { SimdKind::Store };
        self.effect(kind, vec![ptr, v]);
    }

    pub(crate) fn zero_upper(&mut self) {
        self.effect(SimdKind::ZeroUpper, vec![]);
    }

    fn effect(&mut self, kind: SimdKind, args: Vec<Val>) {
        let loc = self.f.loc_stamp;
        let op = Op::Simd { kind, args, imm: 0 };
        self.f.blocks[self.cur as usize].insts.push(Inst { dst: None, ty: FTy::Void, op, loc });
    }

    /// `ptr + j * the size of a vector`, the address of the `j`th vector of a chunk.
    pub(crate) fn vector_at(&mut self, ptr: Val, j: u32) -> Val {
        if j == 0 {
            return ptr;
        }
        let o = self.make_const(FTy::I64, i128::from(j * self.shape.bits / 8));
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
