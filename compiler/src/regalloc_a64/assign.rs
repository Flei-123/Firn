// SPDX-License-Identifier: GPL-2.0-only
//! Register assignment by priority: the densest class picks first, and a register may be shared by every set of
//! classes whose live ranges do not overlap.

use super::classes::{Class, Classes};
use super::ranges::{overlap, Seg};
use std::collections::BTreeMap;

/// Saving and restoring a callee-saved register costs as much as this many accesses at loop depth zero.
const SAVE_COST: u64 = 2;

pub(super) struct Register {
    pub name: &'static str,
    pub callee_saved: bool,
    /// Does the collector read it at a save point? (Meaningless for floats: they are never pointers.)
    pub scanned: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Demand {
    pub survives_call: bool,
    pub survives_collection: bool,
    /// all 128 bits count, and a callee saves only 64 of them
    pub wide: bool,
}

#[derive(Default)]
struct Occupancy {
    taken: BTreeMap<u32, u32>,
}

impl Occupancy {
    fn is_free(&self, segs: &[Seg]) -> bool {
        segs.iter().all(|&(lo, hi)| self.taken.range(..=hi).next_back().map_or(true, |(_, &end)| end < lo))
    }

    fn take(&mut self, segs: &[Seg]) {
        self.taken.extend(segs.iter().copied());
    }
}

pub(super) struct Hint {
    pub class: usize,
    pub register: &'static str,
    pub weight: u64,
}

/// `regs` in order of preference. Returns the register of every class; `None` stays in the frame.
/// `demand[k]` is `None` for a class of the other bank.
pub(super) fn assign(
    classes: &Classes,
    regs: &[Register],
    demand: &[Option<Demand>],
    hints: &[Hint],
) -> Vec<Option<&'static str>> {
    let n = classes.list.len();
    let mut order: Vec<usize> = (0..n).filter(|&k| demand[k].is_some()).collect();
    order.sort_by_key(|&k| (std::cmp::Reverse(classes.list[k].density()), k));
    let wishes = wishes_of(n, hints);
    let partners = partners_of(classes);
    let mut occupied: Vec<Occupancy> = regs.iter().map(|_| Occupancy::default()).collect();
    let mut got: Vec<Option<usize>> = vec![None; n];
    for k in order {
        let Some(need) = demand[k] else { continue };
        let class = &classes.list[k];
        let mut wanted: Vec<(u64, usize)> =
            wishes[k].iter().filter_map(|(r, w)| Some((*w, regs.iter().position(|x| x.name == *r)?))).collect();
        wanted.extend(partners[k].iter().filter_map(|&(p, w)| Some((w, got[p]?))));
        wanted.sort_by_key(|x| std::cmp::Reverse(x.0));
        let used = |r: usize| !occupied[r].taken.is_empty();
        let fits = |r: usize| fits(&regs[r], need, used(r), class) && occupied[r].is_free(&class.segs);
        let pick = wanted.iter().map(|x| x.1).chain(preference(regs, &used)).find(|&r| fits(r));
        if let Some(r) = pick {
            occupied[r].take(&class.segs);
            got[k] = Some(r);
        }
    }
    debug_assert!(shares_are_disjoint(classes, &got));
    got.into_iter().map(|r| r.map(|r| regs[r].name)).collect()
}

fn fits(r: &Register, need: Demand, used: bool, class: &Class) -> bool {
    ((r.callee_saved && !need.wide) || !need.survives_call)
        && (r.scanned || !need.survives_collection)
        && (!r.callee_saved || used || class.weight > SAVE_COST)
}

/// Registers without a save first, then the callee-saved ones already paid for, then new ones.
fn preference(regs: &[Register], used: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..regs.len()).collect();
    order.sort_by_key(|&r| (regs[r].callee_saved, !used(r) && regs[r].callee_saved));
    order
}

fn wishes_of(n: usize, hints: &[Hint]) -> Vec<Vec<(&'static str, u64)>> {
    let mut out = vec![Vec::new(); n];
    for h in hints {
        out[h.class].push((h.register, h.weight));
    }
    out
}

fn partners_of(classes: &Classes) -> Vec<Vec<(usize, u64)>> {
    let mut out = vec![Vec::new(); classes.list.len()];
    for &(a, b, w) in &classes.partners {
        out[a].push((b, w));
        out[b].push((a, w));
    }
    out
}

fn shares_are_disjoint(classes: &Classes, got: &[Option<usize>]) -> bool {
    (0..got.len()).all(|a| {
        (0..a).all(|b| {
            got[a].is_none()
                || got[a] != got[b]
                || !overlap(&classes.list[a].segs, &classes.list[b].segs)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::classes::Bank;
    use super::*;
    use crate::fx::HashMap;

    const REGS: [Register; 2] = [
        Register { name: "x2", callee_saved: false, scanned: false },
        Register { name: "x19", callee_saved: true, scanned: true },
    ];

    fn class(v: u32, segs: &[Seg], weight: u64) -> Class {
        Class { members: vec![v], bank: Bank::Int, segs: segs.to_vec(), weight, pointer: false }
    }

    fn run(list: Vec<Class>, calls: &[bool]) -> Vec<Option<&'static str>> {
        let demand: Vec<Option<Demand>> =
            calls.iter().map(|&c| Some(Demand { survives_call: c, survives_collection: false, wide: false })).collect();
        let classes = Classes { list, of: HashMap::default(), partners: Vec::new() };
        assign(&classes, &REGS, &demand, &[])
    }

    #[test]
    fn a_hole_is_reused() {
        let got = run(vec![class(0, &[(1, 4), (20, 24)], 50), class(1, &[(6, 18)], 40)], &[false, false]);
        assert_eq!(got, vec![Some("x2"), Some("x2")]);
    }

    #[test]
    fn a_value_across_a_call_gets_a_callee_saved_register() {
        assert_eq!(run(vec![class(0, &[(1, 30)], 50)], &[true]), vec![Some("x19")]);
    }

    #[test]
    fn the_densest_class_wins_the_last_register() {
        let got = run(vec![class(0, &[(1, 90)], 9), class(1, &[(5, 9)], 90)], &[true, true]);
        assert_eq!(got, vec![None, Some("x19")]);
    }
}
