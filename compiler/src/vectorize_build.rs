// SPDX-License-Identifier: MPL-2.0
//! Writes the FIR in front of the scalar loop: block by block, with the scalar values of the loop
//! rebuilt there and spread over the lanes.

use crate::fir::{BinOp, BlockId, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;
use crate::simd::SimdKind;
use crate::vectorize::Plan;

pub(crate) struct Em<'a> {
    pub f: &'a mut Func,
    pub cur: BlockId,
    memo: HashMap<Val, Val>,
    /// Blocks that leave for the scalar loop with its values untouched.
    pub fails: Vec<BlockId>,
    pub h: BlockId,
}

impl<'a> Em<'a> {
    pub(crate) fn new(f: &'a mut Func, cur: BlockId, h: BlockId) -> Self {
        Em { f, cur, memo: HashMap::default(), fails: Vec::new(), h }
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

    pub(crate) fn jump(&mut self, to: BlockId) {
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

    pub(crate) fn splat(&mut self, plan: &Plan, v: Val) -> Option<Val> {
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

    pub(crate) fn lane_vec(&mut self, plan: &Plan, init: Val, ty: FTy, op: BinOp) -> Option<Val> {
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

    pub(crate) fn ident_vec(&mut self, op: BinOp) -> Val {
        if op == BinOp::And {
            let m = self.make_const(FTy::U64, u64::MAX as i128);
            self.simd(SimdKind::FromU64, vec![m, m], 0, FTy::V128)
        } else {
            self.simd(SimdKind::Zero, vec![], 0, FTy::V128)
        }
    }

    pub(crate) fn store(&mut self, ptr: Val, v: Val) {
        let loc = self.f.loc_stamp;
        self.f.blocks[self.cur as usize].insts.push(Inst {
            dst: None,
            ty: FTy::Void,
            op: Op::Simd { kind: SimdKind::Store, args: vec![ptr, v], imm: 0 },
            loc,
        });
    }

    /// `ptr + j * 16`, the address of the `j`th vector of a chunk.
    pub(crate) fn vector_at(&mut self, ptr: Val, j: u32) -> Val {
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
