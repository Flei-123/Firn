// SPDX-License-Identifier: GPL-2.0-only
//! Liveness at block borders, counting the reads of the EMITTED instructions: an operand of a folded instruction is
//! read by the consumer, which may sit in a later block (`crate::a64fold`).

use crate::a64fold::Folds;
use crate::fir::{Func, Val};
use crate::usecount::terminator_use;

#[derive(Clone, PartialEq)]
pub(super) struct ValueSet {
    words: Vec<u64>,
}

impl ValueSet {
    fn new(values: usize) -> ValueSet {
        ValueSet { words: vec![0; values / 64 + 1] }
    }

    fn insert(&mut self, v: Val) {
        self.words[v as usize / 64] |= 1 << (v % 64);
    }

    fn contains(&self, v: Val) -> bool {
        self.words[v as usize / 64] >> (v % 64) & 1 == 1
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Val> + '_ {
        self.words.iter().enumerate().flat_map(|(k, &word)| {
            let mut left = word;
            std::iter::from_fn(move || {
                let bit = left.trailing_zeros();
                (left != 0).then(|| {
                    left &= left - 1;
                    k as Val * 64 + bit
                })
            })
        })
    }

    /// `self |= other - without`; did it grow?
    fn add_except(&mut self, other: &ValueSet, without: &ValueSet) -> bool {
        let mut grew = false;
        for ((w, o), x) in self.words.iter_mut().zip(&other.words).zip(&without.words) {
            let now = *w | (o & !x);
            grew |= now != *w;
            *w = now;
        }
        grew
    }
}

pub(super) struct Live {
    /// Linear position of the first instruction of every block; the terminator follows the last one.
    pub start: Vec<usize>,
    pub end: Vec<usize>,
    pub out: Vec<ValueSet>,
}

impl Live {
    pub(super) fn analyse(f: &Func, folds: &Folds) -> Live {
        let (nb, nv) = (f.blocks.len(), f.val_types.len());
        let (mut start, mut end) = (Vec::with_capacity(nb), Vec::with_capacity(nb));
        let mut next = 1;
        for b in &f.blocks {
            start.push(next);
            next += b.insts.len();
            end.push(next);
            next += 1;
        }
        let nothing = ValueSet::new(nv);
        let (mut live_in, defined) = local_sets(f, folds, nv);
        let mut out = vec![ValueSet::new(nv); nb];
        loop {
            let mut changed = false;
            for bi in (0..nb).rev() {
                f.blocks[bi].term.for_each_succ(|s| {
                    out[bi].add_except(&live_in[s as usize], &nothing);
                });
                changed |= live_in[bi].add_except(&out[bi], &defined[bi]);
            }
            if !changed {
                return Live { start, end, out };
            }
        }
    }

    pub(super) fn position(&self, block: usize, inst: usize) -> usize {
        self.start[block] + inst
    }

    /// (block, instruction) at a position; `None` for a terminator.
    pub(super) fn instruction_at(&self, pos: usize) -> Option<(usize, usize)> {
        let block = self.start.partition_point(|&s| s <= pos).checked_sub(1)?;
        (pos < self.end[block]).then(|| (block, pos - self.start[block]))
    }
}

/// Per block: read before any write in it, and written in it.
fn local_sets(f: &Func, folds: &Folds, nv: usize) -> (Vec<ValueSet>, Vec<ValueSet>) {
    let mut buf = Vec::new();
    let mut read = Vec::with_capacity(f.blocks.len());
    let mut written = Vec::with_capacity(f.blocks.len());
    for b in &f.blocks {
        let (mut r, mut w) = (ValueSet::new(nv), ValueSet::new(nv));
        for i in b.insts.iter().filter(|i| !folds.is_folded(i.dst)) {
            folds.reads(i, &mut buf);
            buf.iter().filter(|u| !w.contains(**u)).for_each(|u| r.insert(*u));
            if let Some(d) = i.dst {
                w.insert(d);
            }
        }
        if let Some(v) = terminator_use(&b.term).filter(|v| !w.contains(*v)) {
            r.insert(v);
        }
        read.push(r);
        written.push(w);
    }
    (read, written)
}

#[cfg(test)]
mod tests {
    use super::ValueSet;

    #[test]
    fn a_set_lists_its_members_in_order() {
        let mut s = ValueSet::new(200);
        for v in [130, 0, 63, 64] {
            s.insert(v);
        }
        assert_eq!(s.iter().collect::<Vec<_>>(), vec![0, 63, 64, 130]);
        assert!(s.contains(63) && !s.contains(62));
    }
}
