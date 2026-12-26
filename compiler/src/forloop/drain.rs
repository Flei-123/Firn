// SPDX-License-Identifier: MPL-2.0
//! The loop that drains an iterator:
//!
//! ```text
//! var __it = source            // or `source.iter()` / `source.pairs()`
//! while true {
//!     let __nx = __it.next()
//!     if !__nx.has { break }
//!     let x = __nx.val
//! ```

use super::counted::is_place;
use super::{fill_item, Ids};
use crate::ast::*;
use crate::diag::Span;
use crate::impls::P_CALL;

pub(crate) fn build(ids: &mut Ids, source: Expr, method: Option<&str>, mut body: Block, start: Span) -> Stmt {
    let sp = source.span;
    let tag = format!("{}_{}", start.line, start.col);
    let (it, got) = (format!("{}{}", super::ITERATOR, tag), format!("__nx#{}", tag));
    let mut stmts = Vec::new();
    let init = match method {
        Some(m) => {
            let base = hold(ids, source, &tag, &mut stmts);
            call(ids, m, base, sp)
        }
        None => in_place(source),
    };
    stmts.push(Stmt::Let { name: it.clone(), mutable: true, ty: None, init, span: sp });

    fill_item(&mut body, 0, &mut || field(ids, &got, "val", sp));
    let receiver = ids.name(sp, &it);
    let next = call(ids, "next", receiver, sp);
    let has = field(ids, &got, "has", sp);
    let done = ids.mk(sp, ExprKind::Unary(UnOp::Not, Box::new(has)));
    let leave = Block { stmts: vec![Stmt::Break(start, 0)], span: start, end: start };
    let mut round = vec![
        Stmt::Let { name: got, mutable: false, ty: None, init: next, span: sp },
        Stmt::If { cond: done, then: leave, els: None, span: start },
    ];
    round.append(&mut body.stmts);
    body.stmts = round;
    let end = body.end;
    let forever = ids.mk(sp, ExprKind::Bool(true));
    stmts.push(Stmt::While { cond: forever, body, span: start });
    Stmt::Block(Block { stmts, span: start, end })
}

/// `for x in *p` advances the iterator behind the pointer, not a copy of it.
fn in_place(source: Expr) -> Expr {
    match source.kind {
        ExprKind::Unary(UnOp::Deref, pointer) => *pointer,
        _ => source,
    }
}

/// The method receiver must outlive the iterator, so a temporary gets a name first.
fn hold(ids: &mut Ids, source: Expr, tag: &str, stmts: &mut Vec<Stmt>) -> Expr {
    if is_place(&source) {
        return source;
    }
    let name = format!("__seq#{}", tag);
    let span = source.span;
    let held_as = ids.name(span, &name);
    stmts.push(Stmt::Let { name, mutable: true, ty: None, init: source, span });
    held_as
}

fn call(ids: &mut Ids, method: &str, receiver: Expr, at: Span) -> Expr {
    ids.mk(at, ExprKind::Call(format!("{}{}", P_CALL, method), vec![receiver], at))
}

fn field(ids: &mut Ids, base: &str, name: &str, at: Span) -> Expr {
    let base = ids.name(at, base);
    ids.mk(at, ExprKind::Field(Box::new(base), name.to_string(), at))
}
