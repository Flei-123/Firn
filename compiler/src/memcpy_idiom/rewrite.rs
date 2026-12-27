// SPDX-License-Identifier: MPL-2.0
//! Replaces recognised loops by `Op::MemCopy` in their preheader.

use crate::fx::HashMap;

use super::pattern::{pattern, Context, CopyLoop, Operand};
use crate::fir::{BinOp, FTy, Func, Inst, Op, Term, Val};

/// Run it; returns the number of replaced loops.
pub fn recognise(f: &mut Func) -> usize {
    let loops = find(f);
    let count = loops.len();
    let mut end_values = HashMap::default();
    for l in loops {
        replace(f, &l, &mut end_values);
    }
    crate::mem2reg::replace_uses(f, &end_values);
    count
}

fn find(f: &Func) -> Vec<CopyLoop> {
    let nb = f.blocks.len();
    if nb < 3 || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return Vec::new();
    }
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); nb];
    for (i, b) in f.blocks.iter().enumerate() {
        for s in b.term.successors() {
            let s = s as usize;
            if s < nb && !preds[s].contains(&i) {
                preds[s].push(i);
            }
        }
    }
    let mut defblock: Vec<Option<usize>> = vec![None; f.val_types.len()];
    for (bi, b) in f.blocks.iter().enumerate() {
        for d in b.insts.iter().filter_map(|i| i.dst) {
            if let Some(slot) = defblock.get_mut(d as usize) {
                *slot = Some(bi);
            }
        }
    }
    let dom = crate::mem2reg::dominators(f);
    let cx = Context { f, preds: &preds, defblock: &defblock, dom: &dom };
    let mut used = vec![false; nb];
    let mut loops = Vec::new();
    for h in 0..nb {
        if used[h] {
            continue;
        }
        // Two loops of one round may not share blocks: the second would see stale terminators.
        if let Some(l) = pattern(&cx, h).filter(|l| !used[l.body] && !used[l.pre]) {
            used[l.head] = true;
            used[l.body] = true;
            loops.push(l);
        }
    }
    loops
}

/// `base + start * esz`, computed in the preheader.
fn first_address(f: &mut Func, l: &CopyLoop, o: Operand) -> Val {
    // The primary counter starts at 0.
    if o.counter == 0 {
        return o.base;
    }
    let pre = l.pre as u32;
    let mut off = l.counters[o.counter].start;
    if l.esz > 1 {
        let size = f.push(pre, FTy::U64, Op::Const(l.esz as i128));
        off = f.push(pre, FTy::U64, Op::Bin(BinOp::Mul, off, size));
    }
    let op = if o.is_ptradd { Op::PtrAdd { base: o.base, off } } else { Op::Bin(BinOp::Add, o.base, off) };
    f.push(pre, o.ty, op)
}

fn replace(f: &mut Func, l: &CopyLoop, end_values: &mut HashMap<Val, Val>) {
    let pre = l.pre as u32;
    let loc = f.blocks[l.pre].insts.last().map(|i| i.loc).unwrap_or_default();
    let src = first_address(f, l, l.src);
    let dst = first_address(f, l, l.dst);
    // Behind the loop the primary counter stands at `n`, every other one at `start + n`.
    end_values.insert(l.counters[0].phi, l.n);
    for c in &l.counters[1..] {
        let end = f.push(pre, f.val_types[c.phi as usize], Op::Bin(BinOp::Add, c.start, l.n));
        end_values.insert(c.phi, end);
    }
    let op = Op::MemCopy { dst, src, n: l.n, esz: l.esz };
    f.blocks[l.pre].insts.push(Inst { dst: None, ty: FTy::Void, op, loc });
    f.blocks[l.head].term = Term::Br(l.exit as u32);
}
