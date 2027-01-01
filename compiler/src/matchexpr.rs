// SPDX-License-Identifier: MPL-2.0
use crate::ast::{Block, Expr, ExprKind, Stmt};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::match_pattern::Pattern;
use crate::sema_match::{match_index_of, put_match, take_match, Arm, MatchInfo, MatchKind, MatchOrigin};

pub(crate) fn arm_block(p: &mut Parser, value: bool) -> Block {
    let mut body = if p.at(&TokKind::LBrace) {
        p.block("at the start of a match arm")
    } else {
        single_statement_block(p)
    };
    if value {
        finish(p, &mut body);
    }
    body
}

pub(crate) fn branch(p: &mut Parser, what: &str) -> Option<Expr> {
    if !p.at(&TokKind::LBrace) {
        p.expect(TokKind::LBrace, what);
        return None;
    }
    let body = p.block(what);
    Some(block_value(p, body))
}

fn single_statement_block(p: &mut Parser) -> Block {
    let start = p.span();
    let outer_hoist = std::mem::take(&mut p.hoist);
    let outer_arm_depth = p.arm_depth;
    p.arm_depth = p.depth + 1;
    let stmt = p.stmt();
    p.refuse_pending_pattern();
    p.arm_depth = outer_arm_depth;
    let mut stmts = std::mem::replace(&mut p.hoist, outer_hoist);
    stmts.append(&mut p.pre);
    let last = stmt.span();
    stmts.push(stmt);
    stmts.append(&mut p.after);
    Block { stmts, span: Parser::join(start, last), end: last }
}

// The one rule for value blocks: a lone expression is the value itself.
pub(crate) fn block_value(p: &mut Parser, mut body: Block) -> Expr {
    finish(p, &mut body);
    if body.stmts.len() == 1 && matches!(body.stmts[0], Stmt::Expr(_)) {
        if let Some(Stmt::Expr(e)) = body.stmts.pop() {
            return e;
        }
    }
    block_call(p, body)
}

pub(crate) fn block_call(p: &mut Parser, body: Block) -> Expr {
    let span = body.span;
    let subject = p.mk(span, ExprKind::Int(0));
    let arm = Arm { pat: Pattern::Wild(span), body, guard_len: 0, span };
    let origin = MatchOrigin::Match;
    p.types_match_call(MatchInfo { subject, arms: vec![arm], span, kind: MatchKind::Block, origin })
}

fn finish(p: &mut Parser, body: &mut Block) {
    if let Some(last) = body.stmts.pop() {
        let fixed = tail(p, last);
        body.stmts.push(fixed);
    }
}

fn tail(p: &mut Parser, s: Stmt) -> Stmt {
    match s {
        Stmt::If { cond, then, els: Some(els), span } => Stmt::Expr(if_value(p, cond, then, *els, span)),
        Stmt::Expr(e) => {
            promote_match(p, &e);
            Stmt::Expr(e)
        }
        other => other,
    }
}

fn if_value(p: &mut Parser, cond: Expr, then: Block, els: Stmt, span: Span) -> Expr {
    let a = block_value(p, then);
    let b = match els {
        Stmt::Block(body) => block_value(p, body),
        Stmt::If { cond, then, els: Some(more), span } => if_value(p, cond, then, *more, span),
        _ => {
            p.dg.error_note(
                span,
                "an 'if' expression needs an 'else'".to_string(),
                "without 'else' there would be no value in one of the two cases; \
                 as a statement 'if' works without it"
                    .to_string(),
            );
            p.broken_expr(span)
        }
    };
    p.mk(span, ExprKind::IfElse(Box::new(cond), Box::new(a), Box::new(b)))
}

fn promote_match(p: &mut Parser, e: &Expr) {
    let idx = match &e.kind {
        ExprKind::Call(name, _, _) => match_index_of(name),
        _ => None,
    };
    let mut info = match idx.and_then(take_match) {
        Some(info) if info.kind == MatchKind::Stmt => info,
        _ => return,
    };
    for arm in info.arms.iter_mut() {
        finish(p, &mut arm.body);
    }
    info.kind = MatchKind::Value;
    if let Some(idx) = idx {
        put_match(idx, info);
    }
}
