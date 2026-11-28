// SPDX-License-Identifier: MPL-2.0
use crate::ast::{Expr, ExprKind};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

pub(crate) fn parse(p: &mut Parser) -> Expr {
    let first = p.or_expr();
    if !(p.at(&TokKind::QuestionQuestion) && p.cont()) {
        return first;
    }
    let mut operands = vec![first];
    let mut ops: Vec<Span> = Vec::new();
    while p.at(&TokKind::QuestionQuestion) && p.cont() {
        ops.push(p.bump());
        p.no_q += 1;
        let next = p.or_expr();
        p.no_q -= 1;
        operands.push(next);
    }
    let mut acc = operands.pop().unwrap_or_else(|| unreachable!());
    while let Some(lhs) = operands.pop() {
        let op = ops.pop().unwrap_or_else(|| unreachable!());
        acc = build(p, lhs, acc, op);
    }
    acc
}

fn build(p: &mut Parser, lhs: Expr, rhs: Expr, op: Span) -> Expr {
    let span = Parser::join(lhs.span, rhs.span);
    let (has_base, val_base) = match base_of(p, lhs, op) {
        Some(b) => b,
        None => return rhs,
    };
    let has = p.mk(span, ExprKind::Field(Box::new(has_base), "has".to_string(), op));
    let val = p.mk(span, ExprKind::Field(Box::new(val_base), "val".to_string(), op));
    p.mk(span, ExprKind::IfElse(Box::new(has), Box::new(val), Box::new(rhs)))
}

fn base_of(p: &mut Parser, lhs: Expr, op: Span) -> Option<(Expr, Expr)> {
    if is_path(&lhs) {
        let again = rebuild(p, &lhs);
        return Some((lhs, again));
    }
    if p.stmt_depth == 0 || p.no_q > 0 {
        p.dg.error_note(
            op,
            "'??' is not allowed here",
            "use a plain variable or field before '??' here, or move the expression into a 'let' first",
        );
        return None;
    }
    let tmp = format!("__c#{}_{}", op.line, op.col);
    let sp = lhs.span;
    p.qpend.push((tmp.clone(), lhs, None));
    let a = p.mk(sp, ExprKind::Ident(tmp.clone()));
    let b = p.mk(sp, ExprKind::Ident(tmp));
    Some((a, b))
}

fn is_path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(_) => true,
        ExprKind::Field(base, _, _) => is_path(base),
        _ => false,
    }
}

fn rebuild(p: &mut Parser, e: &Expr) -> Expr {
    match &e.kind {
        ExprKind::Field(base, name, sp) => {
            let inner = rebuild(p, base);
            p.mk(e.span, ExprKind::Field(Box::new(inner), name.clone(), *sp))
        }
        ExprKind::Ident(n) => p.mk(e.span, ExprKind::Ident(n.clone())),
        _ => unreachable!(),
    }
}
