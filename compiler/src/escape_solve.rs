// SPDX-License-Identifier: MPL-2.0
//! The fixed point of the escape summaries (`escape.rs`), as a work list.
//!
//! One run over a function depends on the function and on the summaries of the
//! callees it reads. So a function is run again only when one of those changed,
//! and the findings of its last run are the findings of the whole program run.

use crate::diag::Span;
use crate::fx::{HashMap, HashSet};

pub(crate) type Finding = (Span, String, String, String);

/// What one run over one function produced.
pub(crate) struct Outcome<'p> {
    pub name: &'p str,
    pub found: Vec<u64>,
    pub consulted: Vec<String>,
    pub findings: Vec<Finding>,
}

/// Runs `step` over the functions `checked` until no summary changes (at most
/// `max_rounds` rounds) and returns their findings in the order of `checked`.
pub(crate) fn solve<'p>(
    checked: &[usize],
    sums: &mut HashMap<String, Vec<u64>>,
    max_rounds: u32,
    step: impl Fn(usize, &HashMap<String, Vec<u64>>) -> Outcome<'p>,
) -> Vec<Finding> {
    let mut findings: Vec<Vec<Finding>> = checked.iter().map(|_| Vec::new()).collect();
    let mut readers: HashMap<String, HashSet<usize>> = HashMap::default();
    let mut dirty: Vec<usize> = (0..checked.len()).collect();
    for _ in 0..max_rounds {
        // All runs of a round see the summaries of the previous round: the
        // result of a capped (not converged) run must not depend on the order.
        let mut fresh: Vec<(&str, Vec<u64>)> = Vec::new();
        for &k in &dirty {
            let run = step(checked[k], sums);
            findings[k] = run.findings;
            for callee in run.consulted {
                readers.entry(callee).or_default().insert(k);
            }
            if sums.get(run.name) != Some(&run.found) {
                fresh.push((run.name, run.found));
            }
        }
        dirty.clear();
        for (name, found) in fresh {
            if let Some(users) = readers.get(name) {
                dirty.extend(users.iter().copied());
            }
            sums.insert(name.to_string(), found);
        }
        dirty.sort_unstable();
        dirty.dedup();
        if dirty.is_empty() {
            break;
        }
    }
    // Only after the round cap: report these against the final summaries.
    for k in dirty {
        findings[k] = step(checked[k], sums).findings;
    }
    findings.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Function `i` passes on what function `i + 1` does; the last one keeps.
    #[test]
    fn only_readers_of_a_changed_summary_run_again() {
        const NAMES: [&str; 4] = ["a", "b", "c", "d"];
        let mut sums: HashMap<String, Vec<u64>> = NAMES.iter().map(|n| (n.to_string(), vec![0])).collect();
        let runs = Cell::new(0);
        solve(&[0, 1, 2, 3], &mut sums, 12, |i, sums| {
            runs.set(runs.get() + 1);
            let (found, consulted) = match NAMES.get(i + 1) {
                Some(next) => (sums[*next].clone(), vec![next.to_string()]),
                None => (vec![1], Vec::new()),
            };
            Outcome { name: NAMES[i], found, consulted, findings: Vec::new() }
        });
        assert_eq!(sums["a"], vec![1]);
        assert_eq!(runs.get(), 4 + 3);
    }
}
