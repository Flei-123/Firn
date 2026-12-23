// SPDX-License-Identifier: MPL-2.0
//! Struct literals: `T { f: v }`, the shorthand `T { f }` and the update
//! form `T { f: v, ..base }`.
use crate::ast::{Block, Expr, ExprKind, Stmt, TypeExpr};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

type Field = (String, Expr, Span);

/// `name { ... }` -- '{' is still ahead.
pub(crate) fn parse(p: &mut Parser, name: String, name_span: Span) -> Expr {
    // HOOK alias: `P { .. }` with `type P = Point` builds a `Point`
    let name = crate::alias::hook_struct_name(p, name, name_span);
    p.bump(); // '{'
    let mut fields: Vec<Field> = Vec::new();
    let mut base = None;
    loop {
        if p.at(&TokKind::RBrace) || p.at_eof() {
            break;
        }
        if p.at(&TokKind::DotDot) {
            p.bump();
            base = Some(p.nested_expr());
            break;
        }
        let before = p.pos;
        let Some(f) = field(p) else { break };
        fields.push(f);
        if p.recovering || !p.eat(&TokKind::Comma) {
            break;
        }
        if p.pos == before {
            p.bump();
        }
    }
    let end = p.span();
    p.close(TokKind::RBrace, "at the end of the struct literal");
    let span = Parser::join(name_span, end);
    match base {
        Some(b) => update(p, name, name_span, fields, b, span),
        None => p.mk(span, ExprKind::StructLit(name, fields, name_span)),
    }
}

fn field(p: &mut Parser) -> Option<Field> {
    let (name, span) = p.ident("for a field in the struct literal")?;
    if p.at(&TokKind::Comma) || p.at(&TokKind::RBrace) {
        let value = p.mk(span, ExprKind::Ident(name.clone()));
        return Some((name, value, span));
    }
    if !p.expect(TokKind::Colon, "after the field name in the struct literal") {
        return None;
    }
    let value = p.nested_expr();
    Some((name, value, span))
}

/// `T { f: v, ..base }` is `{ var t: T = base; t.f = v; t }`: the base is
/// copied, or moved when `T` is move-only, so the usual move rules apply.
fn update(p: &mut Parser, ty: String, ty_span: Span, fields: Vec<Field>, base: Expr, span: Span) -> Expr {
    let tmp = format!("__u#{}_{}", ty_span.line, ty_span.col);
    let base_span = base.span;
    let mut stmts = vec![Stmt::Let {
        name: tmp.clone(),
        mutable: true,
        ty: Some(TypeExpr::Named(ty, ty_span)),
        init: base,
        span: base_span,
    }];
    let mut seen: Vec<String> = Vec::new();
    for (name, value, at) in fields {
        if seen.contains(&name) {
            p.dg.error(at, format!("field '{}' is given more than once", name));
        }
        seen.push(name.clone());
        let owner = p.mk(at, ExprKind::Ident(tmp.clone()));
        let target = p.mk(at, ExprKind::Field(Box::new(owner), name, at));
        let stmt_span = Parser::join(at, value.span);
        stmts.push(Stmt::Assign { target, value, span: stmt_span });
    }
    let result = p.mk(span, ExprKind::Ident(tmp));
    stmts.push(Stmt::Expr(result));
    crate::matchexpr::block_call(p, Block { stmts, span, end: span })
}
