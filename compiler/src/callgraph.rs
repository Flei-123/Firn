// SPDX-License-Identifier: MPL-2.0
//! The order in which analyses with a summary per function look at a program:
//! callees first, functions that call each other as one group, sorted by name.
//!
//! A summary then depends on the function and on what it calls, never on where
//! the function stands in the program. `recheck/` relies on that: it analyses a
//! changed function alone and has to get the same summary as a full run.

use crate::ast::{ExprKind, Program};
use crate::fx::HashMap;
use crate::refparam::walk_exprs;
use crate::sema::Checker;

const UNSEEN: usize = usize::MAX;

pub(crate) struct CallGraph {
    /// Per function of the program the functions its body calls.
    pub callees: Vec<Vec<usize>>,
    /// All functions, callees first; a group is one entry.
    pub groups: Vec<Vec<usize>>,
}

impl CallGraph {
    pub(crate) fn new(ck: &Checker, prog: &Program) -> CallGraph {
        let mut index: HashMap<&str, usize> = HashMap::with_capacity_and_hasher(prog.funcs.len(), Default::default());
        for (i, f) in prog.funcs.iter().enumerate() {
            index.entry(f.name.as_str()).or_insert(i);
        }
        let callees: Vec<Vec<usize>> = prog.funcs.iter().map(|f| {
            let mut out: Vec<usize> = Vec::new();
            walk_exprs(&f.body, &mut |e| {
                let ExprKind::Call(name, args, _) = &e.kind else { return };
                let target = crate::impls::call_target(&ck.tcx, &ck.fns, &ck.expr_types, name, args);
                out.extend(target.and_then(|t| index.get(t.as_str()).copied()));
            });
            out.sort_unstable();
            out.dedup();
            out
        }).collect();
        let mut groups = groups_of(&callees);
        for group in &mut groups {
            group.sort_by(|&a, &b| prog.funcs[a].name.cmp(&prog.funcs[b].name));
        }
        CallGraph { callees, groups }
    }

    pub(crate) fn order(&self) -> impl Iterator<Item = usize> + '_ {
        self.groups.iter().flatten().copied()
    }
}

/// The strongly connected components (Tarjan), callees first. No recursion:
/// a call chain can be deeper than the stack of the compiler allows.
pub(crate) fn groups_of(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = edges.len();
    let mut number = vec![UNSEEN; n];
    let mut low = vec![0usize; n];
    let mut open = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut count = 0;
    for root in 0..n {
        if number[root] != UNSEEN {
            continue;
        }
        let mut path: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&mut (v, ref mut next)) = path.last_mut() {
            if *next == 0 {
                number[v] = count;
                low[v] = count;
                count += 1;
                stack.push(v);
                open[v] = true;
            }
            if let Some(&w) = edges[v].get(*next) {
                *next += 1;
                if number[w] == UNSEEN {
                    path.push((w, 0));
                } else if open[w] {
                    low[v] = low[v].min(number[w]);
                }
                continue;
            }
            path.pop();
            if let Some(&(caller, _)) = path.last() {
                low[caller] = low[caller].min(low[v]);
            }
            if low[v] == number[v] {
                let at = stack.iter().rposition(|&w| w == v).unwrap_or(0);
                let group = stack.split_off(at);
                group.iter().for_each(|&w| open[w] = false);
                groups.push(group);
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
        let mut groups = groups_of(edges);
        groups.iter_mut().for_each(|g| g.sort_unstable());
        groups
    }

    #[test]
    fn callees_come_first() {
        assert_eq!(sorted(&[vec![1], vec![2], vec![]]), vec![vec![2], vec![1], vec![0]]);
    }

    #[test]
    fn a_cycle_is_one_group() {
        // 0 -> 1 -> 2 -> 1, 2 -> 3, 4 -> 0 and itself
        let edges = [vec![1], vec![2], vec![1, 3], vec![], vec![0, 4]];
        assert_eq!(sorted(&edges), vec![vec![3], vec![1, 2], vec![0], vec![4]]);
    }

    #[test]
    fn a_long_chain_needs_no_stack() {
        const LENGTH: usize = 200_000;
        let edges: Vec<Vec<usize>> = (0..LENGTH).map(|i| if i + 1 < LENGTH { vec![i + 1] } else { vec![] }).collect();
        assert_eq!(groups_of(&edges).len(), LENGTH);
    }
}
