// SPDX-License-Identifier: MPL-2.0
//! r361: generic type aliases, `type V[T] = Vec[T]`.
//!
//! There is no substitution: a use `V[i32]` reads the target once more with
//! `T` declared as an alias for `i32`, so everything a type may hold works.
//! Like every alias the name is for type positions, and a generic one is
//! visible in its own file only.
//!
//! Twin: lib/firnc1/parser.fi (`alias_apply`).

use crate::alias::{self, Use};
use crate::diag::Span;
use crate::lexer::{TokKind, Token};
use crate::parser::Parser;

/// `[T, U] =` from the token `open` on: the parameter names and the token
/// behind the `=`. `None`: not a well formed parameter list.
pub(crate) fn params_at(toks: &[Token], open: usize) -> Option<(Vec<String>, usize)> {
    let kind = |i: usize| toks.get(i).map(|t| &t.kind);
    if !matches!(kind(open), Some(TokKind::LBracket)) {
        return None;
    }
    let mut params: Vec<String> = Vec::new();
    let mut i = open + 1;
    loop {
        match kind(i) {
            Some(TokKind::Ident(n)) if !params.contains(n) => params.push(n.clone()),
            _ => return None,
        }
        match kind(i + 1) {
            Some(TokKind::Comma) => i += 2,
            Some(TokKind::RBracket) => break,
            _ => return None,
        }
    }
    matches!(kind(i + 2), Some(TokKind::Assign)).then_some((params, i + 3))
}

/// The use `name[..]` of the generic alias number `i`; `name` has been read.
pub(crate) fn expand(p: &mut Parser, i: usize, name: &str, sp: Span) -> Use {
    let (params, target, visiting) = alias::generic_entry(p.file, i);
    if visiting {
        p.dg.error_note(
            sp,
            format!("the type alias '{}' refers to itself", name),
            "an alias is another name for a type; a cycle of aliases names no type at all",
        );
        // the arguments belong to the use; left unread they are a second error
        if p.at(&TokKind::LBracket) {
            p.generic_args();
        }
        return failed(p);
    }
    if !p.at(&TokKind::LBracket) {
        p.dg.error(sp, format!("the generic type alias '{}' needs its type arguments", name));
        return failed(p);
    }
    let Some(args) = p.generic_args() else { return failed(p) };
    if args.len() != params.len() {
        let message = format!(
            "the generic type alias '{}' takes {} type argument(s), found {}",
            name,
            params.len(),
            args.len()
        );
        p.dg.error(sp, message);
        return failed(p);
    }
    match alias::read_bound(p, i, target, params.into_iter().zip(args).collect()) {
        Some(t) => Use::Expanded(t),
        None => failed(p),
    }
}

fn failed(p: &mut Parser) -> Use {
    p.recovering = true;
    Use::Failed
}
