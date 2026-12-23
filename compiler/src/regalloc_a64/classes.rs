// SPDX-License-Identifier: GPL-2.0-only
//! Copy coalescing: values joined by a copy share one register, and the copy disappears, unless one of them is written
//! while the other is still needed. Two ranges may overlap as long as both hold the copied value. The values
//! themselves stay as they are, so analyses that ask for the one definition of a value are not affected.

use super::live::Live;
use super::ranges::{block_weight, normalize, touches, writes_at, Ranges, Seg, ENTRY};
use crate::a64fold::Folds;
use crate::fir::{FTy, Func, Val};
use crate::fx::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bank {
    Int,
    Float,
    /// shares the registers of `Float`
    Vector,
}

pub(super) struct Class {
    pub members: Vec<Val>,
    pub bank: Bank,
    pub segs: Vec<Seg>,
    pub weight: u64,
    pub pointer: bool,
    writes: Vec<Write>,
}

/// A position that writes a member, and the value it copies if it is a move.
struct Write {
    at: u32,
    moved: Option<Val>,
}

impl Class {
    fn single(f: &Func, v: Val, bank: Bank, r: &mut Ranges) -> Class {
        Class {
            members: vec![v],
            bank,
            segs: std::mem::take(&mut r.segs[v as usize]),
            weight: r.weight[v as usize],
            pointer: f.val_ty(v) == FTy::Ptr,
            writes: if (v as usize) < f.params.len() { vec![Write { at: ENTRY, moved: None }] } else { Vec::new() },
        }
    }

    #[cfg(test)]
    pub(super) fn for_test(v: Val, segs: &[Seg], weight: u64) -> Class {
        Class { members: vec![v], bank: Bank::Int, segs: segs.to_vec(), weight, pointer: false, writes: Vec::new() }
    }

    /// Some write of `self` destroys what `other` still needs.
    fn destroys(&self, other: &Class) -> bool {
        self.writes.iter().any(|w| {
            touches(&other.segs, w.at, w.at) && !w.moved.map_or(false, |v| other.members.contains(&v))
        })
    }

    fn absorb(&mut self, other: Class) {
        self.members.extend(other.members);
        self.writes.extend(other.writes);
        self.segs.extend(other.segs);
        normalize(&mut self.segs);
        self.weight = self.weight.saturating_add(other.weight);
        self.pointer |= other.pointer;
    }

    /// Weight per covered position: what a register is worth here.
    pub(super) fn density(&self) -> u128 {
        let len: u64 = self.segs.iter().map(|s| (s.1 - s.0 + 1) as u64).sum();
        self.weight as u128 * 1024 / len.max(1) as u128
    }
}

pub(super) struct Classes {
    pub list: Vec<Class>,
    pub of: HashMap<Val, usize>,
    /// copies between two classes that could not be joined: (one, other, weight)
    pub partners: Vec<(usize, usize, u64)>,
}

struct CopyPair {
    dst: Val,
    src: Val,
    weight: u64,
}

pub(super) fn build(
    f: &Func,
    folds: &Folds,
    live: &Live,
    mut ranges: Ranges,
    depth: &[u32],
    bank_of: impl Fn(Val) -> Option<Bank>,
) -> Classes {
    let mut slots: Vec<Option<Class>> = Vec::new();
    let mut at: HashMap<Val, usize> = HashMap::default();
    for v in 0..f.val_types.len() as Val {
        if ranges.segs[v as usize].is_empty() {
            continue;
        }
        if let Some(bank) = bank_of(v) {
            at.insert(v, slots.len());
            slots.push(Some(Class::single(f, v, bank, &mut ranges)));
        }
    }
    note_writes(f, folds, live, &at, &mut slots);
    let mut left = Vec::new();
    for c in copies(f, folds, depth) {
        let (Some(&a), Some(&b)) = (at.get(&c.dst), at.get(&c.src)) else { continue };
        if a == b || !join(f, &c, a, b, &mut slots, &mut at) {
            left.push(c);
        }
    }
    compact(slots, left)
}

fn note_writes(f: &Func, folds: &Folds, live: &Live, at: &HashMap<Val, usize>, slots: &mut [Option<Class>]) {
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate().filter(|(_, i)| !folds.is_folded(i.dst)) {
            if let Some(class) = i.dst.and_then(|d| at.get(&d)).and_then(|&k| slots[k].as_mut()) {
                class.writes.push(Write { at: writes_at(live.position(bi, ii)), moved: folds.as_move(i) });
            }
        }
    }
}

fn copies(f: &Func, folds: &Folds, depth: &[u32]) -> Vec<CopyPair> {
    let mut pairs = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            if let (Some(src), Some(dst)) = (folds.as_move(i), i.dst) {
                pairs.push(CopyPair { dst, src, weight: block_weight(depth[bi]) });
            }
        }
    }
    pairs.sort_by_key(|c| std::cmp::Reverse(c.weight));
    pairs
}

fn join(f: &Func, c: &CopyPair, a: usize, b: usize, slots: &mut [Option<Class>], at: &mut HashMap<Val, usize>) -> bool {
    if f.no_coalesce.contains(&c.dst) || f.no_coalesce.contains(&c.src) {
        return false;
    }
    let joinable = match (&slots[a], &slots[b]) {
        (Some(x), Some(y)) => x.bank == y.bank && !x.destroys(y) && !y.destroys(x),
        _ => false,
    };
    if !joinable {
        return false;
    }
    if let Some(gone) = slots[b].take() {
        for m in &gone.members {
            at.insert(*m, a);
        }
        if let Some(kept) = slots[a].as_mut() {
            kept.absorb(gone);
        }
    }
    true
}

fn compact(slots: Vec<Option<Class>>, left: Vec<CopyPair>) -> Classes {
    let list: Vec<Class> = slots.into_iter().flatten().collect();
    let mut of = HashMap::default();
    for (k, c) in list.iter().enumerate() {
        for m in &c.members {
            of.insert(*m, k);
        }
    }
    let partners = left
        .iter()
        .filter_map(|c| match (of.get(&c.dst), of.get(&c.src)) {
            (Some(&a), Some(&b)) if a != b => Some((a, b, c.weight)),
            _ => None,
        })
        .collect();
    Classes { list, of, partners }
}
