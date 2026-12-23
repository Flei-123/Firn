// SPDX-License-Identifier: GPL-2.0-only
//! Operations whose operand is itself a small operation A64 does for free: `add x, y, z, lsl #3`,
//! `add x, y, w, sxtw`, `madd`, `msub`.

use super::facts::{is_word, Facts, Spot};
use crate::fir::{BinOp, FTy, Inst, Op, Val};
use crate::fx::HashMap;

pub(crate) enum Operand {
    Shifted { source: Val, mnemonic: &'static str, amount: u32 },
    Widened { source: Val, from: FTy },
    Product { a: Val, b: Val },
}

pub(crate) struct Fused {
    pub other: Val,
    pub operand: Operand,
}

impl Fused {
    pub(super) fn reads(&self, out: &mut Vec<Val>) {
        out.push(self.other);
        match self.operand {
            Operand::Shifted { source, .. } | Operand::Widened { source, .. } => out.push(source),
            Operand::Product { a, b } => out.extend([a, b]),
        }
    }
}

pub(super) fn analyse(cx: &Facts, folded_away: impl Fn(Val) -> bool) -> HashMap<Val, Fused> {
    let mut out = HashMap::default();
    for (bi, b) in cx.f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let (Some(d), Op::Bin(op, x, y)) = (i.dst, &i.op) else { continue };
            if i.ty.is_float() || !matches!(i.ty.bits(), 32 | 64) || folded_away(d) || cx.def(d).is_none() {
                continue;
            }
            // Only the right operand can be shifted; an operation that commutes offers both.
            let commutes = !matches!(op, BinOp::Sub);
            let hit = fuse(cx, (bi, ii), i, *op, *x, *y)
                .or_else(|| commutes.then(|| fuse(cx, (bi, ii), i, *op, *y, *x)).flatten());
            if let Some(fused) = hit {
                out.insert(d, fused);
            }
        }
    }
    out
}

fn fuse(cx: &Facts, at: Spot, user: &Inst, op: BinOp, other: Val, inner: Val) -> Option<Fused> {
    if other == inner || !cx.used_once(inner) || cx.consts.contains_key(&other) {
        return None;
    }
    let (from, def) = cx.def(inner)?;
    if from.0 != at.0 {
        return None;
    }
    let operand = match &def.op {
        Op::Bin(shift @ (BinOp::Shl | BinOp::Shr), x, n) if takes_shifted(op) && def.ty == user.ty => {
            let amount = *cx.consts.get(n)?;
            if !(1..user.ty.bits() as i128).contains(&amount) {
                return None;
            }
            Operand::Shifted { source: *x, mnemonic: mnemonic(*shift, user.ty.signed()), amount: amount as u32 }
        }
        Op::Bin(BinOp::Mul, a, b) if matches!(op, BinOp::Add | BinOp::Sub) && def.ty.bits() == user.ty.bits() => {
            // a multiplication by a constant is a shift or needs the constant in a register anyway
            if [a, b].iter().any(|v| cx.consts.get(v).map_or(false, |c| c.count_ones() == 1)) {
                return None;
            }
            Operand::Product { a: *a, b: *b }
        }
        Op::Cast { src, from } if matches!(op, BinOp::Add | BinOp::Sub) && is_word(user.ty) && from.bits() == 32 => {
            if from.is_float() || !is_word(def.ty) {
                return None;
            }
            Operand::Widened { source: *src, from: *from }
        }
        _ => return None,
    };
    let fused = Fused { other, operand };
    let mut read = Vec::new();
    fused.reads(&mut read);
    read.iter().skip(1).all(|v| cx.unchanged(*v, from, at)).then_some(fused)
}

fn takes_shifted(op: BinOp) -> bool {
    matches!(op, BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor)
}

fn mnemonic(op: BinOp, signed: bool) -> &'static str {
    match (op, signed) {
        (BinOp::Shl, _) => "lsl",
        (_, true) => "asr",
        (_, false) => "lsr",
    }
}
