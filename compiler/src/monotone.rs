// SPDX-License-Identifier: MPL-2.0
//! A counter that moves one way only is bounded by where it starts.
//!
//! `x = 0; while x < 1000 { .. x = x + 1 }`: the loop guard bounds `x` from above, but the lower
//! end of the phi would need a fixpoint over the back edge. Induction gives it directly: every
//! value of the phi is an entry value or an earlier value plus a step that did not wrap.
//!
//! A step counts when its check is still there (it panics instead of wrapping) or when the range
//! of its operand rules the wrap out (the check was removed by an earlier round, or `+%`).

use crate::fir::{BinOp, FTy, Op, Val};
use crate::rangecheck::{ty_range, Ana, Range};

/// Values looked at for one phi; a counter update is a handful of instructions.
const MAX_STEPS: u32 = 24;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Direction {
    Up,
    Down,
    Unchanged,
}

impl Direction {
    fn and(self, other: Direction) -> Option<Direction> {
        match (self, other) {
            (Direction::Unchanged, d) | (d, Direction::Unchanged) => Some(d),
            (a, b) => (a == b).then_some(a),
        }
    }
}

struct Walk {
    root: Val,
    /// Phis on the way back to the root: assumed to hold, checked by the operands around them.
    open: Vec<Val>,
    budget: u32,
    depth: u32,
}

impl<'a> Ana<'a> {
    /// What one-way movement adds to the union of the operands of the phi `root`. `entries` are
    /// the ranges of the incoming values, in the order of `incoming`.
    pub(crate) fn monotone_bound(&self, root: Val, incoming: &[(u32, Val)], entries: &[Range], depth: u32) -> Option<Range> {
        let full = ty_range(self.f.val_ty(root))?;
        let mut moved = Direction::Unchanged;
        let mut start: Option<Range> = None;
        for (&(_, val), &range) in incoming.iter().zip(entries) {
            let mut walk = Walk { root, open: Vec::new(), budget: MAX_STEPS, depth };
            match self.direction(val, &mut walk) {
                Some(d) => moved = moved.and(d)?,
                None => start = Some(start.map_or(range, |s| (s.0.min(range.0), s.1.max(range.1)))),
            }
        }
        let start = start?;
        match moved {
            Direction::Up => Some((start.0, full.1)),
            Direction::Down => Some((full.0, start.1)),
            Direction::Unchanged => Some(start),
        }
    }

    /// How `v` can differ from the root it is computed from; `None` if it is not (only) that.
    fn direction(&self, v: Val, walk: &mut Walk) -> Option<Direction> {
        if v == walk.root || walk.open.contains(&v) {
            return Some(Direction::Unchanged);
        }
        walk.budget = walk.budget.checked_sub(1)?;
        let ty = self.f.val_ty(v);
        if ty != self.f.val_ty(walk.root) {
            return None;
        }
        match self.op_of(v)? {
            Op::Phi { incoming } => {
                walk.open.push(v);
                let mut all = Direction::Unchanged;
                for &(_, x) in incoming {
                    all = all.and(self.direction(x, walk)?)?;
                }
                Some(all)
            }
            Op::CheckedBin { op: op @ (BinOp::Add | BinOp::Sub), a, b, .. } => self.step(v, *op, *a, *b, true, walk),
            Op::Bin(op @ (BinOp::Add | BinOp::Sub), a, b) => self.step(v, *op, *a, *b, false, walk),
            _ => None,
        }
    }

    fn step(&self, v: Val, op: BinOp, a: Val, b: Val, checked: bool, walk: &mut Walk) -> Option<Direction> {
        let constant = |x: Val| match self.op_of(x) {
            Some(Op::Const(c)) => Some(*c),
            _ => None,
        };
        let (from, k) = match (constant(a), constant(b)) {
            (None, Some(k)) => (a, k),
            (Some(k), None) if op == BinOp::Add => (b, k),
            _ => return None,
        };
        let ty = self.f.val_ty(v);
        let delta = if op == BinOp::Add { k } else { k.checked_neg()? };
        // An unsigned constant above the signed half is a large step up, not a negative one.
        if !ty.signed() && k < 0 {
            return None;
        }
        if !checked && !self.stays_inside(v, from, delta, ty, walk.depth) {
            return None;
        }
        let own = match delta {
            0 => Direction::Unchanged,
            d if d > 0 => Direction::Up,
            _ => Direction::Down,
        };
        self.direction(from, walk)?.and(own)
    }

    /// `from + delta` computed by a plain operation does not leave the type.
    fn stays_inside(&self, v: Val, from: Val, delta: i128, ty: FTy, depth: u32) -> bool {
        let (Some(full), Some(home), true) = (ty_range(ty), self.block_of(v), depth > 0) else {
            return false;
        };
        self.range(from, home, depth - 1)
            .and_then(|r| Some((r.0.checked_add(delta)?, r.1.checked_add(delta)?)))
            .map_or(false, |r| r.0 >= full.0 && r.1 <= full.1)
    }
}

#[cfg(test)]
mod tests {
    use crate::fir::{BinOp, Block, CmpOp, FTy, Func, Inst, Op, Term, Val};
    use crate::rangecheck::remove_provable_arith_checks;

    /// `i = start; while i <guard> limit { probe = i <op> 500; i = i <step_op> 1 }` on `i64`.
    fn counter(start: i128, guard: CmpOp, limit: i128, step_op: BinOp, probe: BinOp, checked_step: bool) -> Func {
        let mut f = Func::new("t", vec![], FTy::I64);
        let [first, lim, one, far, i, cond, out, next]: [Val; 8] = std::array::from_fn(|n| {
            f.new_val_pub(if n == 5 { FTy::Bool } else { FTy::I64 })
        });
        let constant = |v: Val, c: i128| Inst::new(Some(v), FTy::I64, Op::Const(c));
        let checked = |v: Val, op, a, b| Inst::new(Some(v), FTy::I64, Op::CheckedBin { op, a, b, msg: "x".into() });
        let step = if checked_step {
            checked(next, step_op, i, one)
        } else {
            Inst::new(Some(next), FTy::I64, Op::Bin(step_op, i, one))
        };
        f.blocks = vec![
            Block {
                id: 0,
                insts: vec![constant(first, start), constant(lim, limit), constant(one, 1), constant(far, 500)],
                term: Term::Br(1),
            },
            Block {
                id: 1,
                insts: vec![
                    Inst::new(Some(i), FTy::I64, Op::Phi { incoming: vec![(0, first), (2, next)] }),
                    Inst::new(Some(cond), FTy::Bool, Op::Cmp { op: guard, ty: FTy::I64, a: i, b: lim }),
                ],
                term: Term::BrCond { cond, then_bb: 2, else_bb: 3 },
            },
            Block { id: 2, insts: vec![checked(out, probe, i, far), step], term: Term::Br(1) },
            Block { id: 3, insts: vec![], term: Term::Ret(Some(i)) },
        ];
        f
    }

    fn probe_is_checked(f: &Func) -> bool {
        matches!(f.blocks[2].insts[0].op, Op::CheckedBin { .. })
    }

    #[test]
    fn a_rising_counter_keeps_its_start_as_lower_bound() {
        let mut f = counter(0, CmpOp::Lt, 1000, BinOp::Add, BinOp::Sub, true);
        remove_provable_arith_checks(&mut f);
        assert!(!probe_is_checked(&f));
    }

    #[test]
    fn a_falling_counter_keeps_its_start_as_upper_bound() {
        let mut f = counter(100, CmpOp::Gt, 0, BinOp::Sub, BinOp::Add, true);
        remove_provable_arith_checks(&mut f);
        assert!(!probe_is_checked(&f));
    }

    #[test]
    fn a_step_that_may_wrap_proves_nothing() {
        let mut f = counter(0, CmpOp::Ne, 1000, BinOp::Add, BinOp::Sub, false);
        remove_provable_arith_checks(&mut f);
        assert!(probe_is_checked(&f));
    }

    #[test]
    fn a_plain_step_under_a_guard_counts() {
        let mut f = counter(0, CmpOp::Lt, 1000, BinOp::Add, BinOp::Sub, false);
        remove_provable_arith_checks(&mut f);
        assert!(!probe_is_checked(&f));
    }
}
