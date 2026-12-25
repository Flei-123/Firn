// SPDX-License-Identifier: MPL-2.0
//! The counting loop over sequences:
//!
//! ```text
//! for __each#L_C in 0 as usize..__each_len(values) {
//!     let x = values[__each#L_C]
//! ```
//! `x` is a copy of the element. The hidden index, and only it, may index a `Vec` or
//! `str` without a bounds check, so the length is read once when the loop starts.
//! `zip` walks to the shorter length.

use super::{fill_item, Ids};
use crate::ast::*;
use crate::diag::Span;
use crate::foreach::{HIDDEN, LEN};

/// `source` is a sequence, `enumerate(seq)` or `zip(a, b)`.
pub(crate) fn build(ids: &mut Ids, source: Expr, mut body: Block, name_span: Span, start: Span) -> Stmt {
    let sp = source.span;
    let (indexed, seqs) = split(source);
    // the loop reads a sequence twice: anything but a place is bound once around it
    let mut held = Vec::new();
    let seqs: Vec<Expr> = seqs.into_iter().enumerate().map(|(k, s)| hold(ids, k, s, start, &mut held)).collect();
    let index = format!("{}{}_{}", HIDDEN, start.line, start.col);
    let first_slot = usize::from(indexed);
    if indexed {
        fill_item(&mut body, 0, &mut || ids.name(sp, &index));
    }
    for (k, seq) in seqs.iter().enumerate() {
        fill_item(&mut body, first_slot + k, &mut || {
            let base = copy_place(ids, seq);
            let at = ids.name(name_span, &index);
            ids.mk(seq.span, ExprKind::Index(Box::new(base), Box::new(at)))
        });
    }
    let end = shortest_len(ids, &seqs, sp);
    let zero = zero_index(ids, sp);
    let body_end = body.end;
    let walk = Stmt::For { name: index, start: zero, end, body, inclusive: false, name_span, span: start };
    if held.is_empty() {
        return walk;
    }
    held.push(walk);
    Stmt::Block(Block { stmts: held, span: start, end: body_end })
}

/// (has an index item, the sequences)
fn split(source: Expr) -> (bool, Vec<Expr>) {
    if super::source::builtin_slots(&source) == 0 {
        return (false, vec![source]);
    }
    match source.kind {
        ExprKind::Call(n, args, _) => (n == "enumerate", args),
        _ => (false, Vec::new()),
    }
}

fn hold(ids: &mut Ids, k: usize, seq: Expr, start: Span, held: &mut Vec<Stmt>) -> Expr {
    if is_place(&seq) {
        return seq;
    }
    let tag = if k == 0 { String::new() } else { k.to_string() };
    let name = format!("__seq{}#{}_{}", tag, start.line, start.col);
    let span = seq.span;
    let held_as = ids.name(span, &name);
    held.push(Stmt::Let { name, mutable: false, ty: None, init: seq, span });
    held_as
}

fn shortest_len(ids: &mut Ids, seqs: &[Expr], sp: Span) -> Expr {
    let len_of = |ids: &mut Ids, seq: &Expr| {
        let arg = copy_place(ids, seq);
        ids.mk(sp, ExprKind::Call(LEN.to_string(), vec![arg], sp))
    };
    let [a, b] = seqs else { return len_of(ids, &seqs[0]) };
    let (la, lb) = (len_of(ids, a), len_of(ids, b));
    let (la2, lb2) = (len_of(ids, a), len_of(ids, b));
    let shorter = ids.mk(sp, ExprKind::Binary(BinOp::Lt, Box::new(la), Box::new(lb)));
    ids.mk(sp, ExprKind::IfElse(Box::new(shorter), Box::new(la2), Box::new(lb2)))
}

fn zero_index(ids: &mut Ids, sp: Span) -> Expr {
    let lit = ids.mk(sp, ExprKind::Int(0));
    ids.mk(sp, ExprKind::Cast(Box::new(lit), TypeExpr::Named("usize".to_string(), sp)))
}

/// Is `e` a place that may be evaluated twice (no calls, no side effects)?
pub(crate) fn is_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(_) => true,
        ExprKind::Field(b, ..) => is_place(b),
        ExprKind::Unary(UnOp::Deref, b) => is_place(b),
        ExprKind::Index(b, i) => is_place(b) && matches!(i.kind, ExprKind::Ident(_) | ExprKind::Int(_)),
        _ => false,
    }
}

/// A copy of a place with FRESH expression ids.
fn copy_place(ids: &mut Ids, e: &Expr) -> Expr {
    let kind = match &e.kind {
        ExprKind::Field(b, f, sp) => ExprKind::Field(Box::new(copy_place(ids, b)), f.clone(), *sp),
        ExprKind::Unary(op, b) => ExprKind::Unary(*op, Box::new(copy_place(ids, b))),
        ExprKind::Index(b, i) => ExprKind::Index(Box::new(copy_place(ids, b)), Box::new(copy_place(ids, i))),
        other => other.clone(),
    };
    ids.mk(e.span, kind)
}
