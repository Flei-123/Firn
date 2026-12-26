// SPDX-License-Identifier: MPL-2.0
//! Parser side: `for PAT in SOURCE { body }` becomes a marker loop.

use super::{item_name, MARKER};
use crate::ast::*;
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::{Parser, TuplePat};

/// The constructor of `std.iter` behind `(a..b)`.
const RANGE_FN: &str = "iter_range";

/// `for name in source { body }`, called once the body is parsed.
pub(crate) fn over_name(p: &mut Parser, name: String, name_span: Span, source: Expr, body: Block, start: Span) -> Stmt {
    let item = placeholder(p, 0, start, name_span);
    let bind = Stmt::Let { name, mutable: false, ty: None, init: item, span: name_span };
    let mut stmts = vec![bind];
    stmts.extend(body.stmts);
    let body = Block { stmts, span: body.span, end: body.end };
    marker(p, source, body, name_span, start)
}

/// `for (a, b) in source`. The bindings are made BEFORE the body is parsed (the
/// `__tup#` numbers run in source order, like firnc1).
pub(crate) fn over_pattern(p: &mut Parser, pat: TuplePat, source: Expr, start: Span) -> Stmt {
    let parts = match &pat {
        TuplePat::Tuple(parts, _) => parts.clone(),
        _ => Vec::new(),
    };
    let sp = source.span;
    let mut stmts = Vec::new();
    // `enumerate(v)` / `zip(a, b)` yield no tuple value: each part has its own item
    if parts.len() == 2 && super::source::builtin_slots(&source) == 2 {
        for (slot, part) in parts.iter().enumerate() {
            let item = placeholder(p, slot, start, sp);
            p.bind_pat(part, item, &mut stmts);
        }
    } else {
        let item = placeholder(p, 0, start, sp);
        p.bind_pat(&pat, item, &mut stmts);
    }
    let body = p.for_pair_body();
    stmts.extend(body.stmts);
    let body = Block { stmts, span: body.span, end: body.end };
    marker(p, source, body, sp, start)
}

fn placeholder(p: &mut Parser, slot: usize, start: Span, at: Span) -> Expr {
    p.mk(at, ExprKind::Ident(item_name(slot, start)))
}

fn marker(p: &mut Parser, source: Expr, body: Block, name_span: Span, start: Span) -> Stmt {
    let end = p.mk(source.span, ExprKind::Int(0));
    Stmt::For {
        name: format!("{}{}_{}", MARKER, start.line, start.col),
        start: source,
        end,
        body,
        inclusive: false,
        name_span,
        span: start,
    }
}

/// `(a..b)` as a value: the start of a chain (`std.iter`). Called behind `( a`.
pub(crate) fn range_value(p: &mut Parser, open: Span, from: Expr) -> Expr {
    let dots = p.bump(); // '..'
    if p.take_range_eq() {
        p.dg.error_note(dots, "an inclusive range is no value", "write `(a..b + 1)`");
    }
    let to = p.nested_expr();
    let end = p.span();
    p.close(TokKind::RParen, "after the end of the range");
    let span = Parser::join(open, end);
    p.mk(span, ExprKind::Call(RANGE_FN.to_string(), vec![from, to], span))
}
