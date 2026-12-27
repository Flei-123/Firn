// SPDX-License-Identifier: MPL-2.0
//! The run-time check: `cond` false trips the bounds-check trap with its own
//! message, so no backend needs a new instruction.

use crate::ast::Expr;
use crate::fir::{BinOp, FTy, Op};
use crate::lower::Lower;

/// Follows the build level, not `#[unchecked]`: the callee relies on it.
pub(crate) fn lower_check(low: &mut Lower, cond: &Expr) -> Option<()> {
    if !crate::checkmode::level_checked() || super::is_proven(cond.id) {
        return Some(());
    }
    let holds = low.lower_expr(cond)?;
    let holds = low.push(FTy::U64, Op::Cast { src: holds, from: FTy::Bool });
    let one = low.constant(FTy::U64, 1);
    let failed = low.push(FTy::U64, Op::Bin(BinOp::Xor, holds, one));
    let msg = super::message(cond.id);
    low.push(FTy::U64, Op::CheckedIdx { idx: failed, len: 1, msg });
    Some(())
}
