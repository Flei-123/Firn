// SPDX-License-Identifier: MPL-2.0
//! `needs SET` / `assumes SET` between result type and body. Both words are
//! contextual. Like `requires`, a clause becomes a marker call at the head of
//! the body, so that monomorphization and module renaming carry it along.

use crate::ast::{ExprKind, Stmt};
use crate::lexer::TokKind;
use crate::parser::Parser;

use super::set::{Set, NAMES};

pub(super) const NEEDS: &str = "__needs";
pub(super) const ASSUMES: &str = "__assumes";

/// The marker name if the current token opens an effect clause.
pub(crate) fn opener(kind: &TokKind) -> Option<&'static str> {
    match kind {
        TokKind::Ident(w) if w == "needs" => Some(NEEDS),
        TokKind::Ident(w) if w == "assumes" => Some(ASSUMES),
        _ => None,
    }
}

/// Parses the clause that `opener` found. The span covers the whole clause,
/// as far as it stands on one line: the suggested edit replaces it.
pub(crate) fn clause(p: &mut Parser, marker: &str) -> Stmt {
    let mut span = p.bump();
    let mut set = Set::NOTHING;
    loop {
        let TokKind::Ident(word) = p.kind() else {
            p.error_here(expected());
            break;
        };
        let word = word.clone();
        let found = if word == "nothing" { Some(Set::NOTHING) } else { Set::named(&word) };
        match found {
            Some(one) => set = set.union(one),
            None => p.error_here(format!("unknown resource '{word}': {}", expected())),
        }
        let at = p.bump();
        if at.line == span.line {
            span.len = at.col + at.len - span.col;
        }
        if !p.eat(&TokKind::Comma) {
            break;
        }
    }
    let bits = p.mk(span, ExprKind::Int(i128::from(set.bits())));
    let call = p.mk(span, ExprKind::Call(marker.to_string(), vec![bits], span));
    Stmt::Expr(call)
}

fn expected() -> String {
    format!("expected 'nothing' or one of {}", NAMES.join(", "))
}
