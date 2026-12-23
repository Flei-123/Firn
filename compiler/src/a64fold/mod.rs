// SPDX-License-Identifier: GPL-2.0-only
//! Instructions that are emitted as part of the instruction that reads their result. The analysis runs before the
//! register allocation: a folded instruction needs no register, and its operands are read by the consumer.

mod address;
mod facts;
mod operand;
mod width;

use crate::fir::{CmpOp, FTy, Func, Inst, Op, Val};
use crate::fx::{HashMap, HashSet};
use crate::simd::SimdKind;

pub(crate) use address::{Address, Shape};
pub(crate) use operand::Operand;
use facts::Facts;
use width::Widths;

/// The compare a `select` evaluates itself.
pub(crate) struct Condition {
    pub op: CmpOp,
    pub ty: FTy,
    pub a: Val,
    pub b: Val,
}

#[derive(Default)]
pub(crate) struct Folds {
    /// address value of loads and stores -> how the access spells it
    pub access: HashMap<Val, Address>,
    /// result of a small operation -> how its only reader spells it
    operands: HashMap<Val, Operand>,
    /// `x + 1` -> `x`, for the `select` that reads it
    pub steps: HashMap<Val, Val>,
    /// condition value -> compare
    pub conditions: HashMap<Val, Condition>,
    /// addresses inside the frame: `sp + constant`, never worth a register for a plain access
    frame: HashSet<Val>,
    pub widths: Widths,
    dead: HashSet<Val>,
}

impl Folds {
    pub(crate) fn analyse(f: &Func, consts: &HashMap<Val, i128>) -> Folds {
        let mut out = Folds { widths: Widths::analyse(f, consts), ..Folds::default() };
        // No rewriting around secrets (SPEC §9.2): the emitted instructions stay the ones that were written down.
        if !f.secret.is_empty() || f.constant_time || std::env::var_os("FIRN_A64_NO_FOLD").is_some() {
            return out;
        }
        let cx = Facts::new(f, consts);
        out.frame = frame_addresses(f);
        out.access = address::analyse(&cx);
        for &v in &out.frame {
            out.access.insert(v, Address { base: v, shape: Shape::Imm(0) });
        }
        out.operands = operand::analyse(&cx, &out.widths, |v| out.access.contains_key(&v));
        out.steps = operand::steps(&cx, |v| out.access.contains_key(&v) || out.operands.contains_key(&v));
        out.conditions = conditions(&cx);
        out.dead = unread(f, &out);
        out
    }

    /// Emitted as part of its consumer (or read by nobody), so it has no code at its own position.
    pub(crate) fn is_folded(&self, dst: Option<Val>) -> bool {
        dst.map_or(false, |d| self.dead.contains(&d))
    }

    /// The access is spelled relative to `sp`.
    pub(crate) fn in_frame(&self, a: &Address) -> bool {
        matches!(a.shape, Shape::Imm(_)) && self.frame.contains(&a.base)
    }

    /// The values the emitted instruction reads out of registers or slots.
    pub(crate) fn reads(&self, i: &Inst, out: &mut Vec<Val>) {
        out.clear();
        if let Some(m) = accessed(i).filter(|m| self.access.contains_key(&m.addr)) {
            self.address_reads(m.addr, out);
            out.extend(m.stored);
            return;
        }
        match &i.op {
            Op::Select { cond, a, b } => {
                match self.conditions.get(cond) {
                    Some(c) => out.extend([c.a, c.b]),
                    None => out.push(*cond),
                }
                out.extend([a, b].map(|v| self.steps.get(v).copied().unwrap_or(*v)));
            }
            Op::Bin(_, a, b) => match self.operand_of(*a, *b) {
                Some((other, operand)) => operand.reads(other, out),
                None => out.extend([*a, *b]),
            },
            op => op.uses(out),
        }
    }

    /// The operand of `a op b` that is computed on the way, and the other one.
    pub(crate) fn operand_of(&self, a: Val, b: Val) -> Option<(Val, &Operand)> {
        let right = self.operands.get(&b).map(|o| (a, o));
        right.or_else(|| self.operands.get(&a).map(|o| (b, o)))
    }

    fn address_reads(&self, addr: Val, out: &mut Vec<Val>) {
        let a = &self.access[&addr];
        if !self.in_frame(a) {
            out.push(a.base);
        }
        if let Shape::Index { idx, .. } = a.shape {
            out.push(idx);
        }
    }

    /// Does this instruction only move a value, bit for bit, into its result?
    pub(crate) fn as_move(&self, i: &Inst) -> Option<Val> {
        match &i.op {
            Op::Copy { src } => Some(*src),
            Op::Cast { src, from }
                if !from.is_float() && !i.ty.is_float() && i.ty != FTy::Bool && self.widths.is_widened(*src, *from) =>
            {
                Some(*src)
            }
            _ => None,
        }
    }
}

/// A memory access whose address the instruction can compute itself.
struct Access {
    addr: Val,
    stored: Option<Val>,
    /// log2 of the octets
    size: u32,
}

fn accessed(i: &Inst) -> Option<Access> {
    let (addr, stored, octets) = match &i.op {
        Op::Load { addr } => (*addr, None, i.ty.bits().max(8) / 8),
        Op::Store { addr, val } => (*addr, Some(*val), i.ty.bits().max(8) / 8),
        Op::Simd { kind: SimdKind::Load, args, .. } => (args[0], None, 16),
        Op::Simd { kind: SimdKind::Store, args, .. } => (args[0], Some(args[1]), 16),
        Op::Simd { kind: SimdKind::Store64, args, .. } => (args[0], Some(args[1]), 8),
        _ => return None,
    };
    (stored != Some(addr)).then_some(Access { addr, stored, size: octets.trailing_zeros() })
}

fn frame_addresses(f: &Func) -> HashSet<Val> {
    let entry = f.blocks.iter().filter(|b| b.id == f.entry()).flat_map(|b| &b.insts);
    entry.filter(|i| matches!(i.op, Op::Alloca { .. })).filter_map(|i| i.dst).collect()
}

/// Compares whose only readers are `select`s of the same block; each of them compares again.
fn conditions(cx: &Facts) -> HashMap<Val, Condition> {
    let mut readers: HashMap<Val, Vec<facts::Spot>> = HashMap::default();
    for (bi, b) in cx.f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            if let Op::Select { cond, .. } = &i.op {
                readers.entry(*cond).or_default().push((bi, ii));
            }
        }
    }
    let mut out = HashMap::default();
    for (v, spots) in readers {
        let Some((at, i)) = cx.def(v) else { continue };
        let Op::Cmp { op, ty, a, b } = &i.op else { continue };
        let all = cx.uses[v as usize] as usize == spots.len();
        let near = |s: &facts::Spot| s.0 == at.0 && cx.unchanged(*a, at, *s) && cx.unchanged(*b, at, *s);
        if all && *ty != FTy::V128 && spots.iter().all(near) {
            out.insert(v, Condition { op: *op, ty: *ty, a: *a, b: *b });
        }
    }
    out
}

/// Pure results nobody reads once the folded forms are in place.
fn unread(f: &Func, folds: &Folds) -> HashSet<Val> {
    let mut count = vec![0u32; f.val_types.len()];
    let mut defs: HashMap<Val, Vec<&Inst>> = HashMap::default();
    let mut buf = Vec::new();
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        folds.reads(i, &mut buf);
        buf.iter().for_each(|u| count[*u as usize] += 1);
        if let Some(d) = i.dst {
            defs.entry(d).or_default().push(i);
        }
    }
    for v in f.blocks.iter().filter_map(|b| crate::usecount::terminator_use(&b.term)) {
        count[v as usize] += 1;
    }
    let mut dead = HashSet::default();
    let mut open: Vec<Val> = defs.keys().copied().filter(|v| count[*v as usize] == 0).collect();
    while let Some(v) = open.pop() {
        let writers = defs.get(&v).map_or(&[][..], |d| d.as_slice());
        if writers.is_empty() || !writers.iter().all(|i| i.op.is_pure()) || !dead.insert(v) {
            continue;
        }
        for i in writers {
            folds.reads(i, &mut buf);
            for u in &buf {
                count[*u as usize] -= 1;
                if count[*u as usize] == 0 {
                    open.push(*u);
                }
            }
        }
    }
    dead
}
