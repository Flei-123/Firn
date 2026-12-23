// SPDX-License-Identifier: MPL-2.0
//! Two versions of a piece of a function: guards in front pick the copy or the original.
//!
//! `signver.rs` copies everything behind the entry block, `loopver.rs` one loop. Both state facts
//! about values with a chain of tests; the copy stands behind the chain, so every pass that reads
//! dominating branches knows the facts there and nowhere else.

use crate::fir::{Block, BlockId, CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::HashMap;

/// The copy of a region. `pad` is the empty block it is entered through.
pub(crate) struct Copy {
    pub pad: BlockId,
    pub blocks: HashMap<BlockId, BlockId>,
    pub vals: HashMap<Val, Val>,
}

pub(crate) fn clonable(op: &Op) -> bool {
    !matches!(
        op,
        Op::Alloca { .. }
            | Op::GcAddr { .. }
            | Op::Select { .. }
            | Op::Barrier { .. }
            | Op::SecureZero { .. }
            | Op::Asm { .. }
            | Op::MmioLoad { .. }
            | Op::MmioStore { .. }
    )
}

fn remap_term(t: &Term, copy: &Copy) -> Term {
    let mv = |v: Val| copy.vals.get(&v).copied().unwrap_or(v);
    let mb = |b: BlockId| copy.blocks.get(&b).copied().unwrap_or(b);
    match t {
        Term::Br(b) => Term::Br(mb(*b)),
        Term::BrCond { cond, then_bb, else_bb } => {
            Term::BrCond { cond: mv(*cond), then_bb: mb(*then_bb), else_bb: mb(*else_bb) }
        }
        Term::Switch { val, ty, cases, default } => Term::Switch {
            val: mv(*val),
            ty: *ty,
            cases: cases.iter().map(|(k, b)| (*k, mb(*b))).collect(),
            default: mb(*default),
        },
        Term::Ret(v) => Term::Ret(v.map(mv)),
        Term::Unset => Term::Unset,
    }
}

/// Appends a copy of `region`, which is entered only from `from` into `entry`. Edges out of the
/// region keep their targets; whoever has phis there completes them.
pub(crate) fn clone_region(f: &mut Func, region: &[BlockId], from: BlockId, entry: BlockId) -> Copy {
    let pad = f.blocks.len() as BlockId;
    let blocks = region.iter().enumerate().map(|(k, &b)| (b, pad + 1 + k as BlockId)).collect();
    let mut copy = Copy { pad, blocks, vals: HashMap::default() };
    for &b in region {
        let defs: Vec<Val> = f.blocks[b as usize].insts.iter().filter_map(|i| i.dst).collect();
        for d in defs {
            let fresh = f.new_val_pub(f.val_ty(d));
            copy.vals.insert(d, fresh);
        }
    }
    f.blocks.push(Block { id: pad, insts: Vec::new(), term: Term::Br(copy.blocks[&entry]) });
    for &b in region {
        let src = f.blocks[b as usize].clone();
        let mut insts = src.insts;
        for inst in insts.iter_mut() {
            inst.dst = inst.dst.map(|d| copy.vals[&d]);
            if let Op::Phi { incoming } = &mut inst.op {
                for (p, v) in incoming.iter_mut() {
                    *p = if *p == from { pad } else { copy.blocks[p] };
                    *v = copy.vals.get(v).copied().unwrap_or(*v);
                }
                incoming.sort_by_key(|(p, _)| *p);
            } else {
                inst.op.for_each_use_mut(|v| {
                    if let Some(n) = copy.vals.get(v) {
                        *v = *n;
                    }
                });
            }
        }
        let term = remap_term(&src.term, &copy);
        f.blocks.push(Block { id: copy.blocks[&b], insts, term });
    }
    copy
}

/// Replaces the jump at the end of `from` into `slow` by one test per value. `fails` appends the
/// condition that sends a value to `slow`; behind the last test stands `fast`. Yields the blocks
/// of the chain, `from` first.
pub(crate) fn emit_guards(
    f: &mut Func,
    from: BlockId,
    slow: BlockId,
    fast: BlockId,
    values: &[Val],
    fails: &dyn Fn(&mut Func, BlockId, Val) -> Val,
) -> Vec<BlockId> {
    let slow_phis: Vec<(usize, Val)> = f.blocks[slow as usize]
        .insts
        .iter()
        .enumerate()
        .filter_map(|(i, inst)| inst.op.phi_value(from).map(|v| (i, v)))
        .collect();
    let mut ids: Vec<BlockId> = vec![from];
    for _ in 1..values.len() {
        ids.push(f.add_block());
    }
    for (k, &v) in values.iter().enumerate() {
        let here = ids[k];
        let next = ids.get(k + 1).copied().unwrap_or(fast);
        let cond = fails(f, here, v);
        f.blocks[here as usize].term = Term::BrCond { cond, then_bb: slow, else_bb: next };
        if k == 0 {
            continue;
        }
        for &(i, v) in &slow_phis {
            if let Op::Phi { incoming } = &mut f.blocks[slow as usize].insts[i].op {
                incoming.push((here, v));
                incoming.sort_by_key(|(p, _)| *p);
            }
        }
    }
    ids
}

/// `v OP constant` as a condition at the end of `block`, both sides read as `ty`.
pub(crate) fn compare_with(f: &mut Func, block: BlockId, op: CmpOp, ty: FTy, v: Val, constant: i128) -> Val {
    let bound = f.push(block, ty, Op::Const(constant));
    f.push(block, FTy::Bool, Op::Cmp { op, ty, a: v, b: bound })
}
