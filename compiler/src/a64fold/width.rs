// SPDX-License-Identifier: GPL-2.0-only
//! How many low bits of the 64-bit register (or slot) of a value can be set. The emitter guarantees nothing above the
//! width of a type, but most instructions leave zeroes there: every write to a `w` register and every narrow load.
//! Where that is known the widening instruction before a use is not needed.

use crate::fir::{BinOp, FTy, Func, Inst, Op, UnOp, Val};
use crate::fx::HashMap;

const WORD: u32 = 64;

#[derive(Default)]
pub(crate) struct Widths {
    bits: Vec<u32>,
}

impl Widths {
    pub(super) fn analyse(f: &Func, consts: &HashMap<Val, i128>) -> Widths {
        let mut w = Widths { bits: vec![0; f.val_types.len()] };
        for b in w.bits.iter_mut().take(f.params.len()) {
            *b = WORD;
        }
        // Starts at "nothing set" and only grows, so a loop variable is judged by what flows into it.
        loop {
            let mut changed = false;
            for i in f.blocks.iter().flat_map(|b| &b.insts) {
                let Some(d) = i.dst.map(|d| d as usize) else { continue };
                let now = w.bits[d].max(w.of_result(i, consts));
                changed |= now != w.bits[d];
                w.bits[d] = now;
            }
            if !changed {
                return w;
            }
        }
    }

    fn of(&self, v: Val) -> u32 {
        self.bits.get(v as usize).copied().unwrap_or(WORD)
    }

    /// Reading `v` as a `ty` widened to 64 bits yields the register as it is.
    pub(crate) fn is_widened(&self, v: Val, ty: FTy) -> bool {
        let bits = ty.bits().max(8);
        bits >= WORD || self.of(v) <= bits - u32::from(ty.signed())
    }

    fn of_result(&self, i: &Inst, consts: &HashMap<Val, i128>) -> u32 {
        let bits = i.ty.bits().max(8);
        // the width the emitter computes in
        let machine = if bits > 32 { WORD } else { 32 };
        match &i.op {
            Op::Const(c) if !i.ty.is_float() => WORD - (i.ty.truncate(*c) as i64 as u64).leading_zeros(),
            Op::Copy { src } => self.of(*src),
            Op::Load { .. } if !i.ty.is_float() => bits,
            Op::Cmp { .. } => 1,
            Op::Select { a, b, .. } => self.of(*a).max(self.of(*b)),
            Op::Un(UnOp::Not, a) if i.ty == FTy::Bool => self.of(*a).max(1).min(32),
            Op::Un(..) => machine,
            Op::Bin(op, a, b) if !i.ty.is_float() => self.of_bin(*op, i.ty, *a, *b, consts).min(machine),
            Op::Cast { from, .. } if from.is_float() || i.ty.is_float() => WORD,
            Op::Cast { .. } if i.ty == FTy::Bool => 1,
            Op::Cast { src, from } if self.is_widened(*src, *from) => self.of(*src),
            Op::Cast { from, .. } if !from.signed() => from.bits().max(8),
            Op::CheckedBin { .. } | Op::CheckedCast { .. } if !i.ty.signed() => bits,
            _ => WORD,
        }
    }

    fn of_bin(&self, op: BinOp, ty: FTy, a: Val, b: Val, consts: &HashMap<Val, i128>) -> u32 {
        let bits = ty.bits().max(8);
        match op {
            BinOp::And => self.of(a).min(self.of(b)),
            BinOp::Or | BinOp::Xor => self.of(a).max(self.of(b)),
            BinOp::Shr if !ty.signed() => match consts.get(&b) {
                Some(&k) if bits >= 32 && (0..bits as i128).contains(&k) => bits - k as u32,
                _ => bits,
            },
            BinOp::Div | BinOp::Rem if !ty.signed() => bits,
            BinOp::Rotr32 => 32,
            _ => WORD,
        }
    }
}
