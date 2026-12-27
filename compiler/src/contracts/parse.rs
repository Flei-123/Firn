// SPDX-License-Identifier: MPL-2.0
//! `requires COND` / `ensures COND` between result type and body. Both words
//! are contextual. They become marker calls at the head of the body, so that
//! monomorphization, module renaming and the ref-parameter rewrite treat the
//! conditions like any other code of the function.

use crate::ast::{Block, ExprKind, Stmt};
use crate::lexer::TokKind;
use crate::parser::Parser;

pub(super) const REQUIRES: &str = "__requires";
pub(super) const ENSURES: &str = "__ensures";

pub(crate) fn clauses(p: &mut Parser) -> Vec<Stmt> {
    let mut out = Vec::new();
    loop {
        let marker = match p.kind() {
            TokKind::Ident(w) if w == "requires" => REQUIRES,
            TokKind::Ident(w) if w == "ensures" => ENSURES,
            _ => return out,
        };
        let span = p.bump();
        let cond = p.cond_expr();
        let call = p.mk(span, ExprKind::Call(marker.to_string(), vec![cond], span));
        out.push(Stmt::Expr(call));
    }
}

pub(crate) fn attach(mut markers: Vec<Stmt>, body: &mut Block) {
    markers.append(&mut body.stmts);
    body.stmts = markers;
}
