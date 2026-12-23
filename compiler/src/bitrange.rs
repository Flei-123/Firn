// SPDX-License-Identifier: MPL-2.0
//! What bit operations prove about the size of their result.
//!
//! `x - ((x >> 1) & m)` cannot go below zero, because clearing bits and shifting right only makes
//! an unsigned value smaller. `(n & 63) | 1` stays below 64, because no operand has a higher bit.

use crate::fir::{BinOp, FTy, Func, Op, Val};
use crate::rangecheck::{Ana, Range};

const MAX_STEPS: u32 = 4;

/// `x <= y` for two unsigned values, because `x` is `y` with bits cleared, shifted or divided away.
pub(crate) fn made_smaller(f: &Func, ana: &Ana, x: Val, y: Val) -> bool {
    !f.val_ty(y).signed() && f.val_ty(y) != FTy::Ptr && derives(f, ana, x, y, MAX_STEPS)
}

fn derives(f: &Func, ana: &Ana, x: Val, y: Val, steps: u32) -> bool {
    if x == y {
        return true;
    }
    if steps == 0 || f.val_ty(x) != f.val_ty(y) {
        return false;
    }
    match ana.op_of(x) {
        Some(Op::Bin(BinOp::And, a, b)) => derives(f, ana, *a, y, steps - 1) || derives(f, ana, *b, y, steps - 1),
        Some(Op::Bin(BinOp::Shr | BinOp::Div | BinOp::Rem, a, _)) => derives(f, ana, *a, y, steps - 1),
        _ => false,
    }
}

/// The range of `a | b` or `a ^ b` for operands that are not negative.
pub(crate) fn merged_bits(op: BinOp, a: Range, b: Range) -> Option<Range> {
    if a.0 < 0 || b.0 < 0 {
        return None;
    }
    let highest = a.1.max(b.1);
    let all_ones = (1i128 << (i128::BITS - highest.leading_zeros())) - 1;
    let least = if op == BinOp::Or { a.0.max(b.0) } else { 0 };
    Some((least, all_ones))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_bits_stay_below_the_next_power_of_two() {
        assert_eq!(merged_bits(BinOp::Or, (0, 63), (1, 1)), Some((1, 63)));
        assert_eq!(merged_bits(BinOp::Xor, (2, 64), (0, 5)), Some((0, 127)));
        assert_eq!(merged_bits(BinOp::Or, (0, 0), (0, 0)), Some((0, 0)));
        assert_eq!(merged_bits(BinOp::Or, (-1, 5), (0, 5)), None);
        assert_eq!(merged_bits(BinOp::Or, (0, u64::MAX as i128), (0, 1)), Some((0, u64::MAX as i128)));
    }

    #[test]
    fn cleared_and_shifted_bits_make_a_value_smaller() {
        let mut f = Func::new("t", vec![FTy::U64, FTy::U64], FTy::U64);
        let one = f.push(0, FTy::U64, Op::Const(1));
        let half = f.push(0, FTy::U64, Op::Bin(BinOp::Shr, 0, one));
        let part = f.push(0, FTy::U64, Op::Bin(BinOp::And, half, 1));
        let more = f.push(0, FTy::U64, Op::Bin(BinOp::Or, half, 1));
        f.set_term(0, crate::fir::Term::Ret(None));
        let ana = Ana::new(&f);
        assert!(made_smaller(&f, &ana, part, 0));
        assert!(made_smaller(&f, &ana, part, 1));
        assert!(!made_smaller(&f, &ana, more, 0));
        assert!(!made_smaller(&f, &ana, 0, part));
    }
}
