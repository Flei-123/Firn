// SPDX-License-Identifier: MPL-2.0
//! `a ?? b`, `a ??= b` and `a?.x`.
//!
//! All three parse into a selection over `a.has` / `a.val` whose other side is
//! a marker call. `optresolve.rs` replaces the markers once the types are
//! known; the marker names cannot be written in source code.
use crate::ast::{Block, Expr, ExprKind, Stmt, UnOp};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

pub(crate) const COALESCE: &str = "??";
pub(crate) const CHAIN: &str = "?.";
pub(crate) const FILL: &str = "??=";

/// The expression level of `??`: right associative, below `||`.
pub(crate) fn parse(p: &mut Parser) -> Expr {
    let first = p.or_expr();
    if !at_operator(p) {
        return first;
    }
    let mut operands = vec![first];
    let mut ops: Vec<Span> = Vec::new();
    while at_operator(p) {
        ops.push(p.bump());
        p.no_q += 1;
        let next = p.or_expr();
        p.no_q -= 1;
        operands.push(next);
    }
    let mut acc = operands.pop().unwrap_or_else(|| unreachable!());
    while let (Some(lhs), Some(op)) = (operands.pop(), ops.pop()) {
        let span = Parser::join(lhs.span, acc.span);
        let subject = subject(p, lhs, op);
        let other = marker(p, COALESCE, vec![acc], span);
        acc = select(p, subject, None, other, span);
    }
    acc
}

fn at_operator(p: &mut Parser) -> bool {
    p.at(&TokKind::QuestionQuestion) && p.cont() && !at_fill(p)
}

/// `??` directly followed by `=`.
pub(crate) fn at_fill(p: &Parser) -> bool {
    p.at(&TokKind::QuestionQuestion) && adjacent(p, TokKind::Assign)
}

/// `?` directly followed by `.`.
pub(crate) fn at_chain(p: &Parser) -> bool {
    p.at(&TokKind::Question) && adjacent(p, TokKind::Dot)
}

fn adjacent(p: &Parser, next: TokKind) -> bool {
    let cur = p.span();
    p.toks
        .get(p.pos + 1)
        .is_some_and(|t| t.kind == next && t.span.line == cur.line && t.span.col == cur.col + cur.len)
}

/// `subject?.member...`: everything behind the `?` applies to the payload.
pub(crate) fn chain(p: &mut Parser, lhs: Expr, q: Span) -> Expr {
    let start = lhs.span;
    let subject = subject(p, lhs, q);
    let body = p.postfix_from(subject.val.clone(), true);
    let span = Parser::join(start, body.span);
    let other = marker(p, CHAIN, Vec::new(), span);
    select(p, subject, Some(body), other, span)
}

struct Subject {
    has: Expr,
    val: Expr,
    /// The `let` that evaluates a left side which must not be written twice.
    bind: Option<Stmt>,
}

fn subject(p: &mut Parser, lhs: Expr, op: Span) -> Subject {
    let span = lhs.span;
    let (first, second, bind) = if is_path(&lhs) {
        (duplicate(p, &lhs), lhs, None)
    } else {
        let tmp = format!("__c#{}_{}", op.line, op.col);
        let first = p.mk(span, ExprKind::Ident(tmp.clone()));
        let second = p.mk(span, ExprKind::Ident(tmp.clone()));
        // `var`: `a()?.bump()` may call a method that takes `*mut self`.
        let bind = Stmt::Let { name: tmp, mutable: true, ty: None, init: lhs, span };
        (first, second, Some(bind))
    };
    let has = p.mk(span, ExprKind::Field(Box::new(first), "has".to_string(), op));
    let val = p.mk(span, ExprKind::Field(Box::new(second), "val".to_string(), op));
    Subject { has, val, bind }
}

fn select(p: &mut Parser, s: Subject, then: Option<Expr>, other: Expr, span: Span) -> Expr {
    let then = then.unwrap_or(s.val);
    let pick = p.mk(span, ExprKind::IfElse(Box::new(s.has), Box::new(then), Box::new(other)));
    match s.bind {
        None => pick,
        Some(bind) => {
            let stmts = vec![bind, Stmt::Expr(pick)];
            crate::matchexpr::block_call(p, Block { stmts, span, end: span })
        }
    }
}

fn marker(p: &mut Parser, name: &str, args: Vec<Expr>, span: Span) -> Expr {
    p.mk(span, ExprKind::Call(name.to_string(), args, span))
}

/// Reading it twice has no effect besides the read.
fn is_path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(_) => true,
        ExprKind::Field(base, _, _) | ExprKind::Unary(UnOp::Deref, base) => is_path(base),
        ExprKind::Index(base, i) => is_path(base) && matches!(i.kind, ExprKind::Int(_) | ExprKind::Ident(_)),
        _ => false,
    }
}

/// A copy of a path with fresh expression ids.
fn duplicate(p: &mut Parser, e: &Expr) -> Expr {
    let kind = match &e.kind {
        ExprKind::Field(base, name, sp) => ExprKind::Field(Box::new(duplicate(p, base)), name.clone(), *sp),
        ExprKind::Unary(op, base) => ExprKind::Unary(*op, Box::new(duplicate(p, base))),
        ExprKind::Index(base, i) => ExprKind::Index(Box::new(duplicate(p, base)), Box::new(duplicate(p, i))),
        other => other.clone(),
    };
    p.mk(e.span, kind)
}

/// `a ??= b` -- the left side is parsed, `??` is current.
pub(crate) fn fill_stmt(p: &mut Parser, target: Expr) -> Stmt {
    let op = p.bump();
    p.bump(); // '='
    let value = p.expr();
    let span = Parser::join(target.span, value.span);
    p.end_stmt();
    if !is_path(&target) {
        p.dg.error_note(op, "'??=' needs a variable or field on the left".to_string(), "move the value into a 'var' first".to_string());
        return Stmt::Error(span);
    }
    let tested = duplicate(p, &target);
    let has = p.mk(span, ExprKind::Field(Box::new(tested), "has".to_string(), op));
    let empty = p.mk(span, ExprKind::Unary(UnOp::Not, Box::new(has)));
    let typed = duplicate(p, &target);
    let value = marker(p, FILL, vec![typed, value], op);
    let body = Block { stmts: vec![Stmt::Assign { target, value, span }], span, end: span };
    Stmt::If { cond: empty, then: body, els: None, span }
}

/// A chain whose value nobody takes (`a?.reset()`) becomes `if a.has { .. }`,
/// so it works for methods without a result.
pub(crate) fn discard(p: &mut Parser, e: Expr) -> Stmt {
    match &e.kind {
        ExprKind::IfElse(_, _, other) if is_marker(other, CHAIN) => {}
        ExprKind::Call(name, _, _) => {
            discard_in_block(name);
            return Stmt::Expr(e);
        }
        _ => return Stmt::Expr(e),
    }
    let span = e.span;
    let ExprKind::IfElse(cond, then, _) = e.kind else { unreachable!() };
    let body = Block { stmts: vec![discard(p, *then)], span, end: span };
    Stmt::If { cond: *cond, then: body, els: None, span }
}

/// The same for a chain on a temporary: the last statement of its value block.
fn discard_in_block(name: &str) {
    use crate::sema_match::{match_index_of, put_match, take_match, MatchKind};
    let Some(idx) = match_index_of(name) else { return };
    let Some(mut info) = take_match(idx) else { return };
    if info.kind == MatchKind::Block {
        let stmts = &mut info.arms[0].body.stmts;
        if let Some(Stmt::Expr(Expr { kind: ExprKind::IfElse(cond, then, other), span, .. })) = stmts.last() {
            if is_marker(other, CHAIN) {
                let span = *span;
                let body = Block { stmts: vec![Stmt::Expr((**then).clone())], span, end: span };
                let test = Stmt::If { cond: (**cond).clone(), then: body, els: None, span };
                stmts.pop();
                stmts.push(test);
                info.kind = MatchKind::Stmt;
            }
        }
    }
    put_match(idx, info);
}

/// The `else` branch of a `??` / `?.` that `optresolve` has not expanded yet.
pub(crate) fn is_unresolved(other: &Expr) -> bool {
    is_marker(other, COALESCE) || is_marker(other, CHAIN)
}

pub(crate) fn is_marker(e: &Expr, which: &str) -> bool {
    matches!(&e.kind, ExprKind::Call(name, _, _) if name == which)
}
