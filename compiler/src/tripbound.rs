// SPDX-License-Identifier: MPL-2.0
//! A counter of a counted loop is bounded by its start plus the trips times its step.
//!
//! `while j < 54 { st8(p, k, ld8(s, j)); k = k + 1; j = j + 1 }`: no guard names `k`, but the loop
//! is left after 54 rounds, so `k` stays below its start plus 54. The same holds one level up: an
//! outer counter that an inner counted loop moves grows by at most the trips of that loop.
//!
//! Only steps by non-negative constants count. The result is a mathematical bound; if it fits the
//! type, no step on the way to it can have wrapped.

use crate::fir::{BinOp, CmpOp, Op, Term, Val};
use crate::fx::HashSet;
use crate::rangecheck::{ty_range, Ana, Range};

/// Definitions looked at for one bound; also ends the walk on a cycle it does not understand.
const BUDGET: u32 = 64;

/// The edges into a phi, split by whether they close a loop.
struct Edges {
    entries: Vec<Val>,
    backs: Vec<Val>,
    latches: Vec<usize>,
}

struct Walk {
    budget: u32,
    depth: u32,
}

impl<'a> Ana<'a> {
    /// The range of the loop header phi `root`; `entries` are the ranges of its incoming values, in
    /// the order of `incoming`.
    pub(crate) fn trip_bound(&self, root: Val, incoming: &[(u32, Val)], entries: &[Range], depth: u32) -> Option<Range> {
        let header = self.block_of(root)?;
        let depth = depth.checked_sub(1)?;
        let full = ty_range(self.f.val_ty(root))?;
        let edges = self.edges(header, incoming);
        if edges.backs.is_empty() || edges.entries.is_empty() {
            return None;
        }
        let mut walk = Walk { budget: BUDGET, depth };
        let per_round = self.hull(&edges.backs, root, &mut walk)?;
        let trips = self.trips(header, &edges.latches, &mut walk)?;
        let start = incoming
            .iter()
            .zip(entries)
            .filter(|((_, v), _)| edges.entries.contains(v))
            .map(|(_, r)| *r)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let top = start.1.checked_add(per_round.1.checked_mul(trips)?)?;
        (top <= full.1).then_some((start.0, top))
    }

    fn edges(&self, header: usize, incoming: &[(u32, Val)]) -> Edges {
        let mut e = Edges { entries: Vec::new(), backs: Vec::new(), latches: Vec::new() };
        for &(from, v) in incoming {
            if self.dominates(header, from as usize) {
                e.backs.push(v);
                e.latches.push(from as usize);
            } else {
                e.entries.push(v);
            }
        }
        e
    }

    /// The smallest and largest amount by which any of `values` exceeds `base`.
    fn hull(&self, values: &[Val], base: Val, walk: &mut Walk) -> Option<(i128, i128)> {
        let mut all: Option<(i128, i128)> = None;
        for &v in values {
            let g = self.gain(v, base, walk)?;
            all = Some(all.map_or(g, |a| (a.0.min(g.0), a.1.max(g.1))));
        }
        all
    }

    /// How much larger than `base` the value `v` is; `None` if `v` is not `base` plus constants.
    fn gain(&self, v: Val, base: Val, walk: &mut Walk) -> Option<(i128, i128)> {
        if v == base {
            return Some((0, 0));
        }
        walk.budget = walk.budget.checked_sub(1)?;
        if self.f.val_ty(v) != self.f.val_ty(base) {
            return None;
        }
        match self.op_of(v)? {
            Op::CheckedBin { op: BinOp::Add, a, b, .. } | Op::Bin(BinOp::Add, a, b) => {
                let constant = |x: Val| match self.op_of(x) {
                    Some(Op::Const(c)) if *c >= 0 => Some(*c),
                    _ => None,
                };
                let (from, k) = match (constant(*a), constant(*b)) {
                    (_, Some(k)) => (*a, k),
                    (Some(k), None) => (*b, k),
                    _ => return None,
                };
                let g = self.gain(from, base, walk)?;
                Some((g.0.checked_add(k)?, g.1.checked_add(k)?))
            }
            Op::Phi { incoming } => self.phi_gain(v, incoming, base, walk),
            _ => None,
        }
    }

    /// A join takes the hull of its operands; the header of an inner loop adds what its rounds add.
    fn phi_gain(&self, phi: Val, incoming: &[(u32, Val)], base: Val, walk: &mut Walk) -> Option<(i128, i128)> {
        let header = self.block_of(phi)?;
        let edges = self.edges(header, incoming);
        let start = self.hull(&edges.entries, base, walk)?;
        if edges.backs.is_empty() {
            return Some(start);
        }
        let per_round = self.hull(&edges.backs, phi, walk)?;
        let trips = self.trips(header, &edges.latches, walk)?;
        Some((start.0, start.1.checked_add(per_round.1.checked_mul(trips)?)?))
    }

    /// How often the loop at `header` can go round, from a test `j < n` of one of its counters that
    /// every round has to pass.
    fn trips(&self, header: usize, latches: &[usize], walk: &mut Walk) -> Option<i128> {
        let mut body: HashSet<usize> = HashSet::default();
        for &l in latches {
            body.extend(crate::licm::natural_loop(header, l, &self.preds));
        }
        let tests: Vec<usize> = body.iter().copied().filter(|&t| latches.iter().all(|&l| self.dominates(t, l))).collect();
        tests.iter().filter_map(|&t| self.trips_by_test(header, t, &body, walk)).min()
    }

    fn trips_by_test(&self, header: usize, at: usize, body: &HashSet<usize>, walk: &mut Walk) -> Option<i128> {
        let Term::BrCond { cond, then_bb, else_bb } = self.f.blocks[at].term else { return None };
        let goes_on_if = match (body.contains(&(then_bb as usize)), body.contains(&(else_bb as usize))) {
            (true, false) => true,
            (false, true) => false,
            _ => return None,
        };
        let &(op, ty, a, b) = self.cmps.get(&cond)?;
        let op = if goes_on_if { op } else { op.negate() };
        // As `counter < limit` or `counter <= limit`.
        let (counter, limit, inclusive) = match op {
            CmpOp::Lt => (a, b, 0),
            CmpOp::Le => (a, b, 1),
            CmpOp::Gt => (b, a, 0),
            CmpOp::Ge => (b, a, 1),
            _ => return None,
        };
        let Some(Op::Phi { incoming }) = self.op_of(counter) else { return None };
        if self.block_of(counter)? != header || self.f.val_ty(counter) != ty {
            return None;
        }
        let edges = self.edges(header, incoming);
        let step = self.hull(&edges.backs, counter, walk)?;
        let top = self.range(limit, at, walk.depth)?.1.checked_add(inclusive)?.checked_sub(1)?;
        // The counter itself must not wrap in the round after the last one the test let through.
        if step.0 < 1 || top.checked_add(step.1)? > ty_range(ty)?.1 {
            return None;
        }
        let entries = incoming.iter().filter(|(_, v)| edges.entries.contains(v));
        let starts = entries.map(|&(from, v)| self.range(v, from as usize, walk.depth).map(|r| r.0));
        let low = starts.collect::<Option<Vec<_>>>()?.into_iter().min()?;
        Some(if top < low { 0 } else { top.checked_sub(low)? / step.0 + 1 })
    }
}
