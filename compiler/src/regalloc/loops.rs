// SPDX-License-Identifier: MPL-2.0
//! Loop depth and loop range helpers used for spill weights.

use super::*;

/// Loop depth per block (approximation: back edge u->v with v <= u spans
/// the blocks [v, u]).
pub(crate) fn loop_depth(f: &Func) -> Vec<u32> {
    let nb = f.blocks.len();
    let mut depth = vec![0u32; nb];
    for (u, b) in f.blocks.iter().enumerate() {
        for s in b.term.successors() {
            let v = s as usize;
            if v <= u && v < nb {
                for d in depth.iter_mut().take(u + 1).skip(v) {
                    *d += 1;
                }
            }
        }
    }
    for d in depth.iter_mut() {
        if *d > 4 {
            *d = 4;
        }
    }
    depth
}

/// The instruction ranges of the loops (round 90). A back edge `u -> v` with
/// `v <= u` makes every position from the start of block `v` to the end of
/// block `u` part of one loop.
///
/// It exists for the promoted cells. A cell holds a variable, and a variable
/// in a loop is read again AFTER the back edge: its register has to survive
/// the whole loop, not just the stretch between its first and its last
/// access. Until round 90 that was answered by giving every cell the
/// interval `[0, last access]` -- which covers every loop that starts after
/// the beginning of the function, and covers it at the price of ALSO
/// crossing everything that happens before the cell is ever touched.
///
/// In `bench/firn/matmul.fi` that was three calls to `alloc()` in the first
/// ten instructions of `main`. Nine cells, all of them "crossing a call"
/// because of those three, all nine competing for the five callee-saved
/// registers -- five of them lost and went to the stack, among them the
/// counters of the innermost loop. Measured with `FIRN_RA_STATS=1`:
/// `cellivs=9 cellslost=5`.
#[allow(dead_code)]
pub(super) fn loop_ranges(f: &Func, block_start: &[usize], block_end: &[usize]) -> Vec<(usize, usize)> {
    let nb = f.blocks.len();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (u, b) in f.blocks.iter().enumerate() {
        for sbb in b.term.successors() {
            let v = sbb as usize;
            if v <= u && v < nb {
                out.push((block_start[v], block_end[u]));
            }
        }
    }
    out
}

/// Widens `[s, e]` until it contains every loop it touches, or gives up.
///
/// Monotone: `s` only falls, `e` only rises, both bounded by the function,
/// and a pass that changes nothing is the fixpoint. A pass that DOES change
/// something has absorbed at least one range, so `loops.len() + 1` passes
/// are enough -- and if that is somehow not enough, the answer is `None` and
/// the caller falls back to the interval that was always safe (`[0, last
/// access]`). Never a half widened range: that would be a wrong-code bug of
/// exactly the kind this round exists to stop making.
#[allow(dead_code)]
pub(super) fn widen_to_loops(mut s: usize, mut e: usize, loops: &[(usize, usize)]) -> Option<(usize, usize)> {
    for _ in 0..=loops.len() {
        let mut changed = false;
        for &(ls, le) in loops {
            // ranges that OVERLAP the interval pull it out to their own ends
            if ls <= e && s <= le {
                if ls < s {
                    s = ls;
                    changed = true;
                }
                if le > e {
                    e = le;
                    changed = true;
                }
            }
        }
        if !changed {
            return Some((s, e));
        }
    }
    None
}

/// Loop depth of every block (0 = not in a loop): the number of natural
/// loops it lies in.
pub(crate) fn natural_loop_depth(f: &Func) -> Vec<u32> {
    let n = f.blocks.len();
    let mut depth = vec![0u32; n];
    if n < 2 {
        return depth;
    }
    let dt = crate::mem2reg::idoms(f);
    let dominates = |a: usize, b: usize| -> bool {
        let mut x = b;
        for _ in 0..=n {
            if x == a {
                return true;
            }
            let up = dt.idom[x] as usize;
            if up == x {
                return false;
            }
            x = up;
        }
        false
    };
    for (bi, blk) in f.blocks.iter().enumerate() {
        if dt.rpo_num[bi] == usize::MAX {
            continue;
        }
        for sb in blk.term.successors() {
            let h = sb as usize;
            // a dominator comes first in reverse postorder: forward edges need no walk
            if h < n && dt.rpo_num[h] <= dt.rpo_num[bi] && dominates(h, bi) {
                for x in crate::licm::natural_loop(h, bi, &dt.preds) {
                    depth[x] += 1;
                }
            }
        }
    }
    depth
}

/// All blocks, those in the most loops first; blocks of the same depth stay in order.
pub(super) fn deepest_loops_first(f: &Func) -> Vec<usize> {
    let depth = natural_loop_depth(f);
    let mut order: Vec<usize> = (0..f.blocks.len()).collect();
    order.sort_by_key(|&b| std::cmp::Reverse(depth[b]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arm_of_the_loop_comes_before_the_block_behind_it() {
        let mut f = Func::new("t", vec![FTy::Bool], FTy::U64);
        let (head, behind, arm, latch) = (f.add_block(), f.add_block(), f.add_block(), f.add_block());
        f.set_term(0, Term::Br(head));
        f.set_term(head, Term::BrCond { cond: 0, then_bb: arm, else_bb: latch });
        f.set_term(arm, Term::Br(latch));
        f.set_term(latch, Term::BrCond { cond: 0, then_bb: head, else_bb: behind });
        f.set_term(behind, Term::Ret(None));
        assert_eq!(deepest_loops_first(&f), [head, arm, latch, 0, behind].map(|b| b as usize));
    }
}
