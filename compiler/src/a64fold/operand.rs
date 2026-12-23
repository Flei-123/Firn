// SPDX-License-Identifier: GPL-2.0-only
//! Operations whose operand is itself a small operation A64 does for free: `add x, y, z, lsl #3`,
//! `add x, y, w, sxtw`, `madd`, `msub`, `ubfx`, `csinc`.

use super::facts::{Facts, Spot};
use super::width::Widths;
use crate::fir::{BinOp, FTy, Inst, Op, Val};
use crate::fx::HashMap;

pub(crate) enum Operand {
    Shifted { source: Val, mnemonic: &'static str, amount: u32 },
    Widened { source: Val, from: FTy },
    Product { a: Val, b: Val },
    /// `(source >> low) & (2^width - 1)`: the mask is part of the instruction
    Field { source: Val, low: u32, width: u32 },
}

impl Operand {
    fn sources(&self) -> [Option<Val>; 2] {
        match *self {
            Operand::Shifted { source, .. } | Operand::Widened { source, .. } | Operand::Field { source, .. } => {
                [Some(source), None]
            }
            Operand::Product { a, b } => [Some(a), Some(b)],
        }
    }

    pub(super) fn reads(&self, other: Val, out: &mut Vec<Val>) {
        if !matches!(self, Operand::Field { .. }) {
            out.push(other);
        }
        out.extend(self.sources().into_iter().flatten());
    }
}

/// Inner result -> what its only reader computes instead of reading it.
pub(super) fn analyse(cx: &Facts, widths: &Widths, in_address: impl Fn(Val) -> bool) -> HashMap<Val, Operand> {
    let mut out = HashMap::default();
    for (bi, b) in cx.f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let (Some(d), Op::Bin(op, x, y)) = (i.dst, &i.op) else { continue };
            if i.ty.is_float() || !matches!(i.ty.bits(), 32 | 64) || in_address(d) {
                continue;
            }
            // Only the right operand can be shifted; an operation that commutes offers both.
            let commutes = !matches!(op, BinOp::Sub);
            for (other, inner) in [(*x, *y), (*y, *x)].into_iter().take(1 + commutes as usize) {
                if let Some(operand) = fuse(cx, widths, (bi, ii), i, *op, other, inner) {
                    out.insert(inner, operand);
                    break;
                }
            }
        }
    }
    out
}

fn fuse(cx: &Facts, widths: &Widths, at: Spot, user: &Inst, op: BinOp, other: Val, inner: Val) -> Option<Operand> {
    if other == inner || !cx.used_once(inner) {
        return None;
    }
    let (from, def) = cx.def(inner)?;
    if from.0 != at.0 {
        return None;
    }
    let operand = field(cx, user, op, other, def).or_else(|| {
        let better_as_immediate =
            op != BinOp::Sub && has_immediate_form(cx, op, user.ty, other) && !set_before_the_loop(cx, other, at);
        (!better_as_immediate).then(|| operand_form(cx, widths, user, op, def)).flatten()
    })?;
    operand.sources().into_iter().flatten().all(|v| cx.unchanged(v, from, at)).then_some(operand)
}

/// Then a register for the constant is paid once, and the shifted operand saves an instruction in every round.
fn set_before_the_loop(cx: &Facts, constant: Val, at: Spot) -> bool {
    cx.def(constant).map_or(false, |(from, _)| cx.depth[from.0] < cx.depth[at.0])
}

fn has_immediate_form(cx: &Facts, op: BinOp, ty: FTy, v: Val) -> bool {
    let Some(&c) = cx.consts.get(&v) else { return false };
    let wide = ty.bits() > 32;
    match op {
        BinOp::Add => crate::regalloc_a64::arith_imm(c as i64),
        _ => crate::a64enc::logical_imm(if wide { c as u64 } else { c as u32 as u64 }, wide).is_some(),
    }
}

fn operand_form(cx: &Facts, widths: &Widths, user: &Inst, op: BinOp, def: &Inst) -> Option<Operand> {
    let sums = matches!(op, BinOp::Add | BinOp::Sub);
    match &def.op {
        Op::Bin(shift @ (BinOp::Shl | BinOp::Shr), x, n) if takes_shifted(op) && def.ty == user.ty => {
            let amount = shift_amount(cx, user.ty, *n)?;
            Some(Operand::Shifted { source: *x, mnemonic: mnemonic(*shift, user.ty.signed()), amount })
        }
        Op::Bin(BinOp::Mul, a, b) if sums && !def.ty.is_float() && def.ty.bits() == user.ty.bits() => {
            // a multiplication by a power of two is a shift
            let power = [a, b].iter().any(|v| cx.consts.get(v).map_or(false, |c| c.count_ones() == 1));
            (!power).then_some(Operand::Product { a: *a, b: *b })
        }
        Op::Cast { src, from } if sums && def.ty.bits() == user.ty.bits() && !def.ty.is_float() => {
            let narrow = !from.is_float() && *from != FTy::Bool && from.bits() < def.ty.bits();
            // An operand that is already widened costs nothing as it is, and the plain form is the faster one.
            (narrow && !widths.is_widened(*src, *from)).then_some(Operand::Widened { source: *src, from: *from })
        }
        _ => None,
    }
}

fn shift_amount(cx: &Facts, ty: FTy, n: Val) -> Option<u32> {
    let amount = *cx.consts.get(&n)?;
    (1..ty.bits() as i128).contains(&amount).then_some(amount as u32)
}

/// `(x >> low) & (2^width - 1)`
fn field(cx: &Facts, user: &Inst, op: BinOp, mask: Val, def: &Inst) -> Option<Operand> {
    let Op::Bin(BinOp::Shr, x, n) = &def.op else { return None };
    let mask = *cx.consts.get(&mask)? as u64;
    if op != BinOp::And || def.ty != user.ty || mask == 0 || mask & mask.wrapping_add(1) != 0 {
        return None;
    }
    let (low, width) = (shift_amount(cx, user.ty, *n)?, mask.count_ones());
    (low + width <= user.ty.bits()).then_some(Operand::Field { source: *x, low, width })
}

/// `x + 1` that only a `select` of the same block reads -> `x`: `csinc` adds the one.
pub(super) fn steps(cx: &Facts, in_address: impl Fn(Val) -> bool) -> HashMap<Val, Val> {
    let mut out = HashMap::default();
    for (bi, b) in cx.f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let Op::Select { a, b, .. } = &i.op else { continue };
            let step = [*b, *a].into_iter().find_map(|v| Some((v, stepped(cx, i, (bi, ii), v)?)));
            if let Some((v, source)) = step.filter(|s| a != b && !in_address(s.0)) {
                out.insert(v, source);
            }
        }
    }
    out
}

fn stepped(cx: &Facts, select: &Inst, at: Spot, v: Val) -> Option<Val> {
    let (from, def) = cx.def(v)?;
    let Op::Bin(BinOp::Add, x, one) = &def.op else { return None };
    let fits = def.ty == select.ty && matches!(def.ty.bits(), 32 | 64) && !def.ty.is_float();
    let local = from.0 == at.0 && cx.used_once(v) && cx.unchanged(*x, from, at);
    (fits && local && cx.consts.get(one) == Some(&1)).then_some(*x)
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
