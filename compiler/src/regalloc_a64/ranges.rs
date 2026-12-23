// SPDX-License-Identifier: GPL-2.0-only
//! Live ranges with holes. Positions are doubled: the instruction at linear position `p` reads at `2p` and writes
//! at `2p + 1`, so a value that dies in an instruction and the result of that instruction do not overlap.

use super::consts::wants_register;
use super::live::Live;
use crate::a64fold::Folds;
use crate::fir::{Func, Val};
use crate::fx::HashMap;
use crate::usecount::terminator_use;

/// Inclusive on both ends.
pub(super) type Seg = (u32, u32);

/// Parameters are all written by the prologue at this point, dead ones included.
pub(super) const ENTRY: u32 = 1;

pub(super) fn reads_at(p: usize) -> u32 {
    2 * p as u32
}

pub(super) fn writes_at(p: usize) -> u32 {
    2 * p as u32 + 1
}

pub(super) struct Ranges {
    /// sorted and disjoint, per value
    pub segs: Vec<Vec<Seg>>,
    /// instructions a register saves, weighted by loop depth: uses and definitions, and for a constant the uses
    /// that have no immediate form
    pub weight: Vec<u64>,
}

pub(super) const fn block_weight(depth: u32) -> u64 {
    10u64.saturating_pow(depth)
}

pub(super) fn build(f: &Func, live: &Live, depth: &[u32], folds: &Folds, constants: &HashMap<Val, i64>) -> Ranges {
    let nv = f.val_types.len();
    let mut r = Ranges { segs: vec![Vec::new(); nv], weight: vec![0; nv] };
    for bi in 0..f.blocks.len() {
        scan_block(f, live, bi, block_weight(depth[bi]), folds, constants, &mut r);
    }
    for v in 0..f.params.len() {
        r.segs[v].push((ENTRY, ENTRY));
        r.weight[v] += 1;
    }
    r.segs.iter_mut().for_each(normalize);
    r
}

fn scan_block(
    f: &Func,
    live: &Live,
    bi: usize,
    w: u64,
    folds: &Folds,
    constants: &HashMap<Val, i64>,
    r: &mut Ranges,
) {
    let b = &f.blocks[bi];
    let block_end = live.end[bi];
    let mut open: HashMap<Val, u32> = live.out[bi].iter().map(|v| (v, writes_at(block_end))).collect();
    let count = |weight: &mut Vec<u64>, v: Val| weight[v as usize] = weight[v as usize].saturating_add(w);
    if let Some(v) = terminator_use(&b.term) {
        count(&mut r.weight, v);
        open.entry(v).or_insert(reads_at(block_end));
    }
    let mut buf: Vec<Val> = Vec::new();
    for (ii, i) in b.insts.iter().enumerate().rev() {
        if folds.is_folded(i.dst) {
            continue;
        }
        let p = live.position(bi, ii);
        if let Some(d) = i.dst {
            if !constants.contains_key(&d) {
                count(&mut r.weight, d);
            }
            let end = open.remove(&d).unwrap_or(writes_at(p));
            r.segs[d as usize].push((writes_at(p), end));
        }
        folds.reads(i, &mut buf);
        for &u in &buf {
            if constants.get(&u).map_or(true, |&c| wants_register(i, u, c, folds)) {
                count(&mut r.weight, u);
            }
            open.entry(u).or_insert(reads_at(p));
        }
    }
    for (v, end) in open {
        r.segs[v as usize].push((reads_at(live.start[bi]), end));
    }
}

pub(super) fn normalize(s: &mut Vec<Seg>) {
    s.sort_unstable();
    let mut out: Vec<Seg> = Vec::with_capacity(s.len());
    for &(a, b) in s.iter() {
        match out.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    *s = out;
}

pub(super) fn overlap(a: &[Seg], b: &[Seg]) -> bool {
    let (mut i, mut k) = (0, 0);
    while i < a.len() && k < b.len() {
        if a[i].1 < b[k].0 {
            i += 1;
        } else if b[k].1 < a[i].0 {
            k += 1;
        } else {
            return true;
        }
    }
    false
}

/// Some segment covers a position in `lo..=hi`.
pub(super) fn touches(s: &[Seg], lo: u32, hi: u32) -> bool {
    let k = s.partition_point(|seg| seg.1 < lo);
    s.get(k).map_or(false, |seg| seg.0 <= hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_segments_join_and_holes_stay() {
        let mut s = vec![(8, 9), (2, 4), (5, 6)];
        normalize(&mut s);
        assert_eq!(s, vec![(2, 6), (8, 9)]);
    }

    #[test]
    fn death_and_birth_in_one_instruction_do_not_overlap() {
        assert!(!overlap(&[(3, reads_at(5))], &[(writes_at(5), 20)]));
        assert!(overlap(&[(3, 11)], &[(11, 20)]));
        assert!(!overlap(&[(1, 4), (20, 24)], &[(6, 18)]));
    }
}
