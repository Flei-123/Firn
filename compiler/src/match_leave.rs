// SPDX-License-Identifier: MPL-2.0
//! Control flow of the forms built on `match`: the `else` block of
//! `let .. else` must leave, and a `break` inside an arm leaves the loop
//! around the `match`.
//!
//! Twin: lib/firnc1/matchcheck.fi (leaving) and retflow.fi.

use crate::ast::{Block, Expr, ExprKind, Stmt};
use crate::sema_match::{match_index_of, match_info, MatchInfo};

fn info_of(e: &Expr) -> Option<MatchInfo> {
    match &e.kind {
        ExprKind::Call(name, _, _) => match_index_of(name).and_then(match_info),
        _ => None,
    }
}

/// Does any arm of the `match` `e` hold what `found` looks for?
pub(crate) fn any_arm(e: &Expr, found: impl Fn(&Block) -> bool) -> bool {
    info_of(e).is_some_and(|mi| mi.arms.iter().any(|a| found(&a.body)))
}

/// Does every path through the block leave: `return`, `break`, `continue` or a
/// loop without an end?
pub(crate) fn block_leaves(b: &Block) -> bool {
    b.stmts.iter().any(stmt_leaves)
}

fn stmt_leaves(s: &Stmt) -> bool {
    match s {
        Stmt::Return { .. } | Stmt::Break(..) | Stmt::Continue(..) => true,
        Stmt::Block(b) => block_leaves(b),
        Stmt::If { then, els: Some(els), .. } => block_leaves(then) && stmt_leaves(els),
        Stmt::Expr(e) => info_of(e)
            .is_some_and(|mi| !mi.arms.is_empty() && mi.arms.iter().all(|a| block_leaves(&a.body))),
        other => crate::sema::block_returns(&Block { stmts: vec![other.clone()], span: other.span(), end: other.span() }),
    }
}
