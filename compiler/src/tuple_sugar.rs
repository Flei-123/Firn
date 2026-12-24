// SPDX-License-Identifier: MPL-2.0
//! r364: tuple patterns outside `let` -- `(a, b) = f()` and tuple parameters.
//! Both are rewritten while parsing into the hidden `let __tup#k#n` that
//! `let (a, b) = ..` already uses, so nothing after the parser knows them.
//!
//! Twin: the `tuple_assign` / `par_pattern_*` functions of lib/firnc1/parser.fi.

use crate::ast::{Block, Expr, ExprKind, Stmt, TUPLE_LIT};
use crate::diag::Span;
use crate::parser::{Parser, TuplePat};

/// A parameter written as a pattern: the hidden name it is passed under.
pub(crate) type ParamPattern = (String, TuplePat);

/// The elements of a tuple literal, as the parser keeps them.
type Places = [(String, Expr, Span)];

/// `(a, v[i], (c, _)) = value`: the value is evaluated as a whole first, so
/// `(a, b) = (b, a)` swaps.
pub(crate) fn assign(p: &mut Parser, places: &Places, value: Expr, span: Span) -> Stmt {
    let tmp = temp(p, places.len());
    let mut rest = Vec::new();
    assign_parts(p, places, &tmp, &mut rest);
    p.after.append(&mut rest);
    Stmt::Let { name: tmp, mutable: false, ty: None, init: value, span }
}

fn temp(p: &mut Parser, arity: usize) -> String {
    let name = format!("__tup#{}#{}", p.tup_seq, arity);
    p.tup_seq += 1;
    name
}

fn assign_parts(p: &mut Parser, places: &Places, tmp: &str, out: &mut Vec<Stmt>) {
    for (i, (_, place, _)) in places.iter().enumerate() {
        if matches!(&place.kind, ExprKind::Ident(n) if n == "_") {
            continue;
        }
        let span = place.span;
        let base = p.mk(span, ExprKind::Ident(tmp.to_string()));
        let part = p.mk(span, ExprKind::Field(Box::new(base), i.to_string(), span));
        match &place.kind {
            ExprKind::StructLit(name, inner, _) if name == TUPLE_LIT => {
                let sub = temp(p, inner.len());
                out.push(Stmt::Let { name: sub.clone(), mutable: false, ty: None, init: part, span });
                assign_parts(p, inner, &sub, out);
            }
            _ => out.push(Stmt::Assign { target: place.clone(), value: part, span }),
        }
    }
}

/// A parameter that starts with `(`: the hidden name, its span and pattern.
pub(crate) fn param(p: &mut Parser) -> Option<(Span, ParamPattern)> {
    let span = p.span();
    let pattern = p.tuple_pattern()?;
    let name = format!("__arg#{}", p.tup_seq);
    p.tup_seq += 1;
    Some((span, (name, pattern)))
}

/// Takes the parameters apart at the start of the body.
pub(crate) fn bind_params(p: &mut Parser, patterns: Vec<ParamPattern>, body: &mut Block) {
    let mut lets = Vec::new();
    for (name, pattern) in patterns {
        let span = match &pattern {
            TuplePat::Name(_, sp) | TuplePat::Tuple(_, sp) => *sp,
            TuplePat::Skip => continue,
        };
        let whole = p.mk(span, ExprKind::Ident(name));
        p.bind_pat(&pattern, whole, &mut lets);
    }
    body.stmts.splice(0..0, lets);
}
