// SPDX-License-Identifier: MPL-2.0
//! Block emission order and layout loop depth.

use super::*;

/// **Block layout along traces** (round 51).
///
/// So far the blocks were printed in their FIR numbering. Wherever neither
/// `then` nor `else` happened to be the next block, another `jmp` stood
/// behind the conditional jump — in the tokenizer at 641 places, measured at
/// **28.414.304 of 775.569.867 instructions (3,66 %)** for these
/// unconditional jumps alone:
///
/// ```text
/// cmp  -0x18(%rbp),%r8
/// jae  40dbd4          ; then
/// jmp  40dbe0          ; else — could have been a fallthrough
/// ```
///
/// The method is the usual greedy trace building: from `bb0` the preferred
/// successor is followed as long as it is still free; once the trace breaks
/// off, it carries on at the smallest block not yet placed. Preferred is the
/// `else` branch — `emit_block` turns the condition around itself if `then`
/// follows instead, so no case gets lost.
///
/// **Why this cannot break anything.** The order concerns the OUTPUT
/// exclusively. Every block has one explicit terminator, and `emit_block`
/// leaves a jump out only when its target really does follow immediately
/// (`next`). Liveness analysis, intervals and register choice keep working
/// on the FIR order and are not touched here — a value still lies in the
/// same place for its whole lifetime, exactly as it did before this
/// change.
///
/// Can be switched off with `FIRN_NO_LAYOUT=1` (troubleshooting).
pub(super) fn emit_order(f: &Func) -> Vec<usize> {
    let n = f.blocks.len();
    if std::env::var_os("FIRN_NO_LAYOUT").is_some() {
        return (0..n).collect();
    }
    // ROUND SPEED -- THE LOOP BODY IS THE HOT SIDE, NOT THE EXIT.
    //
    // The trace used to prefer `else_bb` unconditionally. At a loop head
    // `brcond i < n, body, exit` the `else` side is the EXIT -- the one edge
    // of the whole loop that is taken exactly once. So the exit fell through
    // and the body was placed somewhere else, which cost the loop TWO taken
    // jumps per iteration:
    //
    //     head: cmp r12, 240
    //           jb   body        <- taken, every pass
    //     exit: ...              <- fallthrough, reached once
    //     body: ...
    //           jmp  head        <- taken, every pass
    //
    // With the loop depth as the tiebreaker the body falls through and the
    // conditional jump becomes the not-taken one:
    //
    //     head: cmp r12, 240
    //           jae  exit        <- NOT taken, every pass
    //     body: ...
    //           jmp  head        <- taken
    //
    // `emit_block` inverts the condition itself when `then` is the next
    // block, so no case is lost. Layout only -- liveness, intervals and
    // register choice all keep working on the FIR order.
    let depth = layout_depth(f);
    let mut placed = vec![false; n];
    let mut out: Vec<usize> = Vec::with_capacity(n);
    let mut free = 0usize;
    let mut b = 0usize;
    while out.len() < n {
        // Lay a trace as long as the preferred successor is still free.
        loop {
            placed[b] = true;
            out.push(b);
            let w = match &f.blocks[b].term {
                Term::Br(t) => Some(*t as usize),
                Term::BrCond { then_bb, else_bb, .. } => {
                    let el = *else_bb as usize;
                    let th = *then_bb as usize;
                    let el_free = el < n && !placed[el];
                    let th_free = th < n && !placed[th];
                    // The deeper nested successor wins; on a tie the old
                    // preference for `else` stands.
                    let take_then = th_free
                        && (!el_free
                            || depth.get(th).copied().unwrap_or(0)
                                > depth.get(el).copied().unwrap_or(0));
                    if take_then {
                        Some(th)
                    } else if el_free {
                        Some(el)
                    } else {
                        Some(th)
                    }
                }
                Term::Switch { default, .. } => Some(*default as usize),
                Term::Ret(_) | Term::Unset => None,
            };
            match w {
                Some(t) if t < n && !placed[t] => b = t,
                _ => break,
            }
        }
        // ROUND SPEED -- A LOOP IS LAID OUT IN ONE PIECE.
        //
        // When the trace breaks, the old rule carried on at the lowest
        // block not yet placed. That interleaves regions that have nothing
        // to do with each other. `bench/firn/bubblesort.fi`: the `if x > y`
        // arm of the innermost loop ended up 0xa1 octets past the loop,
        // BEHIND the whole final summing loop, and the conditional jump to
        // it grew from a two octet `jg rel8` to a six octet `jg rel32` --
        // inside the hot loop, and the swap it jumps to is taken on a good
        // half of the comparisons.
        //
        // Carrying on with the DEEPEST unplaced block instead keeps the
        // rest of the loop next to the loop. Ties go to the lowest number,
        // so sibling loops of the same depth stay in their old order.
        while free < n && placed[free] {
            free += 1;
        }
        if free >= n {
            break;
        }
        let mut best = free;
        for i in (free + 1)..n {
            if !placed[i] && depth[i] > depth[best] {
                best = i;
            }
        }
        b = best;
    }
    out
}

/// ROUND SPEED -- loop depth per block, over the NATURAL LOOPS.
///
/// `loop_depth` above answers the same question with an approximation: a
/// back edge `u -> v` with `v <= u` counts the block NUMBERS `v..=u` one
/// deeper. That is right whenever a loop body is numbered contiguously and
/// wrong the moment it is not -- and `lower.rs` numbers an `if` inside a
/// loop AFTER the block that follows the loop. `bench/firn/bytecount.fi`:
///
///     bb7:  brcond k < n, bb15, bb8      <- the loop head
///     bb8:  ...                          <- the EXIT, but inside the outer loop
///     bb14: br bb7                       <- the latch
///     bb15: ...                          <- the body, numbered past the latch
///
/// The back edge is `bb14 -> bb7`, so the approximation counts `bb7..=bb14`
/// and gives the body `bb15` depth 0 while the exit `bb8` gets 2 (it lies
/// inside the outer pass loop as well). The layout of round 2 then picked
/// the EXIT as the fallthrough -- exactly the case it was written to avoid,
/// on the hottest loop of that benchmark.
///
/// This one asks the definition instead: a back edge is an edge `b -> h`
/// whose target dominates its source, and the natural loop belonging to it
/// is `h` plus everything that reaches `b` without passing `h`
/// (`licm.rs` uses the same one). Every block of that body counts one
/// deeper.
///
/// It is used by the block layout alone -- a wrong number here can cost a
/// jump, never correctness. The existing `loop_depth` stays untouched: the
/// register allocator reads it, and changing what the allocator sees is a
/// different round from changing where the blocks are printed.
pub(super) fn layout_depth(f: &Func) -> Vec<u32> {
    let n = f.blocks.len();
    let mut d = vec![0u32; n];
    if n < 2 || n > 1024 {
        return d;
    }
    // The same cheap pre-check `licm.rs` uses: if every edge goes strictly
    // forward the graph is acyclic and there is no natural loop to find.
    let any_backward = f
        .blocks
        .iter()
        .enumerate()
        .any(|(b, blk)| blk.term.successors().into_iter().any(|s| (s as usize) <= b));
    if !any_backward {
        return d;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return d;
    }
    let preds = crate::mem2reg::preds(f);
    let dom = crate::mem2reg::dominators(f);
    let mut body = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    for b in 0..n {
        for s in f.blocks[b].term.successors() {
            let h = s as usize;
            if h >= n || !dom.has(b, h) {
                continue;
            }
            body.iter_mut().for_each(|x| *x = false);
            body[h] = true;
            stack.clear();
            if b != h {
                body[b] = true;
                stack.push(b);
            }
            while let Some(x) = stack.pop() {
                for &p in &preds[x] {
                    if !body[p] {
                        body[p] = true;
                        stack.push(p);
                    }
                }
            }
            for (i, inside) in body.iter().enumerate() {
                if *inside {
                    d[i] += 1;
                }
            }
        }
    }
    d
}

/// ROUND SPEED -- which blocks get a `.p2align 4` in front of them.
///
/// The target of a BACKWARD edge in the block numbering. That is a superset
/// of the real loop heads (a numbering that is not in reverse post order can
/// have a backward edge without a loop), and a superset is exactly right
/// here: aligning a block that is not a loop head wastes at most ten bytes,
/// missing one costs a fetch window per iteration. No dominator matrix
/// needed for that.
///
/// On with `FIRN_ALIGN_LOOPS=1` -- see `docs/ROUNDSPEED.md`, round 4:
/// measured, it wins on one benchmark and loses on another.
pub(super) fn loop_entry_flags(f: &Func) -> Vec<bool> {
    let n = f.blocks.len();
    let mut out = vec![false; n];
    if std::env::var_os("FIRN_ALIGN_LOOPS").is_none() {
        return out;
    }
    for (b, blk) in f.blocks.iter().enumerate() {
        for s in blk.term.successors() {
            let h = s as usize;
            if h < n && h <= b {
                out[h] = true;
            }
        }
    }
    out
}
