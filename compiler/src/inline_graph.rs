// SPDX-License-Identifier: MPL-2.0
//! Who calls whom, and which functions call each other in a circle.
//!
//! The graph is taken once, before a phase of the inliner. Embedding g into f
//! replaces the edge f->g by f->callees(g), which f reached through g anyway:
//! a function never reaches more than it did at the start.

use crate::fir::{Module, Op};
use crate::fx::HashMap;

pub(crate) struct CallGraph {
    callees: Vec<Vec<usize>>,
    /// Functions with the same number reach each other.
    circle: Vec<u32>,
    recursive: Vec<bool>,
}

impl CallGraph {
    pub(crate) fn new(m: &Module, idx: &HashMap<String, usize>) -> CallGraph {
        let callees = crate::parfn::map_slice(&m.funcs, |f| {
            let insts = f.blocks.iter().flat_map(|b| &b.insts);
            let mut found: Vec<usize> = insts
                .filter_map(|i| match &i.op {
                    Op::Call { name, .. } => idx.get(name).copied(),
                    _ => None,
                })
                .collect();
            found.sort_unstable();
            found.dedup();
            found
        });
        let (circle, recursive) = circles(&callees);
        CallGraph { callees, circle, recursive }
    }

    /// Per function, what it calls directly.
    pub(crate) fn callees(&self) -> &[Vec<usize>] {
        &self.callees
    }

    /// Does `callee` call its caller again, directly or through others? The
    /// caller reaches the callee, so it does exactly when both are in one circle.
    pub(crate) fn calls_back(&self, callee: usize, caller: usize) -> bool {
        self.circle[callee] == self.circle[caller]
    }

    /// Can `g` reach itself through at least one call?
    pub(crate) fn self_recursive(&self, g: usize) -> bool {
        self.recursive[g]
    }

    pub(crate) fn callers(&self) -> Vec<Vec<usize>> {
        let mut callers: Vec<Vec<usize>> = vec![Vec::new(); self.callees.len()];
        for (c, called) in self.callees.iter().enumerate() {
            called.iter().for_each(|&g| callers[g].push(c));
        }
        callers
    }
}

/// Tarjan's strongly connected components, without recursion: the number of
/// the component of every function, and whether it can reach itself.
fn circles(callees: &[Vec<usize>]) -> (Vec<u32>, Vec<bool>) {
    let n = callees.len();
    let mut circle = vec![0u32; n];
    let mut recursive = vec![false; n];
    let mut found = 0u32;
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut counter = 0usize;
    let mut work: Vec<(usize, usize)> = Vec::new();
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        work.push((root, 0));
        while let Some((v, k)) = work.pop() {
            if k == 0 {
                index[v] = counter;
                low[v] = counter;
                counter += 1;
                stack.push(v);
                on_stack[v] = true;
            }
            if let Some(&w) = callees[v].get(k) {
                work.push((v, k + 1));
                recursive[v] |= w == v;
                if index[w] == usize::MAX {
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if low[v] != index[v] {
                continue;
            }
            let first = stack.iter().rposition(|&w| w == v).unwrap_or(0);
            let members = stack.split_off(first);
            for &w in &members {
                on_stack[w] = false;
                circle[w] = found;
                recursive[w] |= members.len() > 1;
            }
            found += 1;
        }
    }
    (circle, recursive)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reaches(callees: &[Vec<usize>], from: usize, to: usize) -> bool {
        let mut seen = vec![false; callees.len()];
        let mut stack = callees[from].clone();
        while let Some(f) = stack.pop() {
            if !std::mem::replace(&mut seen[f], true) {
                stack.extend(&callees[f]);
            }
        }
        seen[to]
    }

    #[test]
    fn circles_match_reachability() {
        // a -> b <-> a, c alone, d calls itself, e -> a, f <-> g
        let callees = vec![vec![1], vec![2, 0], vec![], vec![3], vec![0, 5], vec![6], vec![5]];
        let (circle, recursive) = circles(&callees);
        for f in 0..callees.len() {
            assert_eq!(recursive[f], reaches(&callees, f, f), "function {f}");
            for &g in &callees[f] {
                assert_eq!(circle[f] == circle[g], reaches(&callees, g, f) || f == g, "{f} calls {g}");
            }
        }
    }
}
