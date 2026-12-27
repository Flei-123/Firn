// SPDX-License-Identifier: MPL-2.0
//! The fixed point of the escape summaries (`escape.rs`), as a work list.
//!
//! One run over a function depends on the function and on the summaries of the
//! callees it reads. So a function is run again only when one of those changed,
//! and the findings of its last run are the findings of the whole program run.
//! A summary only ever grows, so the end is reached and does not depend on the order.

use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use std::collections::BTreeSet;

pub(crate) type Finding = (Span, String, String, String);

/// What one run over one function produced.
pub(crate) struct Outcome<'p> {
    pub name: &'p str,
    pub found: Vec<u64>,
    pub consulted: Vec<String>,
    pub findings: Vec<Finding>,
}

/// Runs `step` over the functions `order` (callees first keeps the repeats rare) until no
/// summary changes and returns their findings in that order.
pub(crate) fn solve<'p>(
    order: &[usize],
    sums: &mut HashMap<String, Vec<u64>>,
    step: impl Fn(usize, &HashMap<String, Vec<u64>>) -> Outcome<'p>,
) -> Vec<Finding> {
    let mut findings: Vec<Vec<Finding>> = order.iter().map(|_| Vec::new()).collect();
    let mut readers: HashMap<String, HashSet<usize>> = HashMap::default();
    let mut dirty: BTreeSet<usize> = (0..order.len()).collect();
    while let Some(k) = dirty.pop_first() {
        let run = step(order[k], sums);
        findings[k] = run.findings;
        for callee in run.consulted {
            readers.entry(callee).or_default().insert(k);
        }
        if grow(sums, run.name, &run.found) {
            dirty.extend(readers.get(run.name).into_iter().flatten());
        }
    }
    findings.into_iter().flatten().collect()
}

fn grow(sums: &mut HashMap<String, Vec<u64>>, name: &str, found: &[u64]) -> bool {
    let known = sums.entry(name.to_string()).or_default();
    if known.len() < found.len() {
        known.resize(found.len(), 0);
    }
    let mut grown = false;
    for (old, new) in known.iter_mut().zip(found) {
        grown |= *new & !*old != 0;
        *old |= *new;
    }
    grown
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const NAMES: [&str; 4] = ["a", "b", "c", "d"];

    /// Function `i` passes on what function `i + 1` does; the last one does what `last` says.
    fn chain(order: &[usize], last: impl Fn(&HashMap<String, Vec<u64>>) -> u64) -> (HashMap<String, Vec<u64>>, u32) {
        let mut sums: HashMap<String, Vec<u64>> = NAMES.iter().map(|n| (n.to_string(), vec![0])).collect();
        let runs = Cell::new(0);
        solve(order, &mut sums, |i, sums| {
            runs.set(runs.get() + 1);
            let (found, consulted) = match NAMES.get(i + 1) {
                Some(next) => (sums[*next].clone(), vec![next.to_string()]),
                None => (vec![last(sums)], vec!["a".to_string()]),
            };
            Outcome { name: NAMES[i], found, consulted, findings: Vec::new() }
        });
        (sums, runs.get())
    }

    #[test]
    fn callees_first_needs_one_run_each() {
        let (sums, runs) = chain(&[3, 2, 1, 0], |_| 1);
        assert_eq!(sums["a"], vec![1]);
        // "d" reads "a", so it runs once more
        assert_eq!(runs, 4 + 1);
    }

    #[test]
    fn the_result_does_not_depend_on_the_order() {
        let cyclic = |sums: &HashMap<String, Vec<u64>>| sums["a"][0] | 2;
        let (forward, _) = chain(&[0, 1, 2, 3], cyclic);
        let (backward, _) = chain(&[3, 2, 1, 0], cyclic);
        for name in NAMES {
            assert_eq!(forward[name], vec![2]);
            assert_eq!(forward[name], backward[name]);
        }
    }
}
