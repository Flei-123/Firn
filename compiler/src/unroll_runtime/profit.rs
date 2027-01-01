// SPDX-License-Identifier: MPL-2.0
//! Skips loops which are visibly too short for four copies: they would only pay
//! the entry test, and the extra live values can push a hot loop of the same
//! function onto the stack.

use crate::fir::{BinOp, Func, Op, Term, Val};
use crate::rangecheck::{Ana, DEPTH};

use super::find::{Loop, FACTOR};

/// An array shorter than this bounds the trip count too low to pay.
const MIN_ARRAY: u64 = 8 * FACTOR as u64;
/// The range analysis is not worth its time in bigger functions.
const MAX_ANALYSED_BLOCKS: usize = 512;
/// Phis looked through behind a versioned loop.
const MERGE_DEPTH: usize = 2;

pub(super) fn runs_long_enough(f: &Func, l: &Loop) -> bool {
    !indexes_short_array(f, l) && !is_remainder_loop(f, l) && !has_small_limit(f, l)
}

fn indexes_short_array(f: &Func, l: &Loop) -> bool {
    f.blocks[l.body].insts.iter().any(|i| matches!(i.op, Op::CheckedIdx { len, .. } if len < MIN_ARRAY))
}

/// `len = 1 + x % 6; while c < len`.
fn has_small_limit(f: &Func, l: &Loop) -> bool {
    f.blocks.len() <= MAX_ANALYSED_BLOCKS
        && Ana::new(f).range(l.limit, l.pre, DEPTH).is_some_and(|r| r.1 < i128::from(MIN_ARRAY))
}

/// `while i + 8 <= n { i += 8 }  while i < n { i += 1 }`: the second loop runs
/// fewer times than the first one steps.
fn is_remainder_loop(f: &Func, l: &Loop) -> bool {
    incoming(f, l.iv).iter().any(|&(q, init)| q != l.body && left_by_wide_loop(f, init, l.limit, MERGE_DEPTH))
}

/// Whether `v` is the counter of a loop with a wider step and the same limit,
/// possibly merged from the versions of that loop.
fn left_by_wide_loop(f: &Func, v: Val, limit: Val, depth: usize) -> bool {
    incoming(f, v).iter().any(|&(q, next)| {
        (steps_widely(f, v, next) && tests_limit(f, q, limit))
            || (depth > 0 && left_by_wide_loop(f, next, limit, depth - 1))
    })
}

fn incoming(f: &Func, phi: Val) -> Vec<(usize, Val)> {
    match def(f, phi) {
        Some(Op::Phi { incoming }) => incoming.iter().map(|&(q, v)| (q as usize, v)).collect(),
        _ => Vec::new(),
    }
}

fn steps_widely(f: &Func, phi: Val, next: Val) -> bool {
    let (a, b) = match def(f, next) {
        Some(Op::Bin(BinOp::Add, a, b)) => (*a, *b),
        Some(Op::CheckedBin { op: BinOp::Add, a, b, .. }) => (*a, *b),
        _ => return false,
    };
    let step = if a == phi { b } else { a };
    (a == phi || b == phi) && matches!(def(f, step), Some(&Op::Const(c)) if c > 1)
}

/// Whether the loop closed by `latch` compares against `limit` in its latch or
/// in the head the latch jumps to.
fn tests_limit(f: &Func, latch: usize, limit: Val) -> bool {
    let head = match f.blocks[latch].term {
        Term::Br(t) => t as usize,
        _ => latch,
    };
    f.blocks[head].insts.iter().any(|i| matches!(i.op, Op::Cmp { a, b, .. } if a == limit || b == limit))
}

fn def(f: &Func, v: Val) -> Option<&Op> {
    f.blocks.iter().flat_map(|b| &b.insts).find(|i| i.dst == Some(v)).map(|i| &i.op)
}
