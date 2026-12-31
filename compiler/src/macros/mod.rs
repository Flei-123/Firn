// SPDX-License-Identifier: MPL-2.0
//! `macro name(p: expr, b: block) { .. }`: token-level macros, expanded right
//! after lexing and local to their file. firnc1 twin: `lib/firnc1/macro*.fi`.

mod decl;
mod splice;

pub(crate) use splice::hole_uses;

use crate::diag::Diags;
use crate::lexer::{TokKind, Token};

const KEYWORD: &str = "macro";

pub(crate) fn expand(tokens: Vec<Token>, dg: &mut Diags) -> Vec<Token> {
    if !tokens.iter().any(|t| is_word(t, KEYWORD)) {
        return tokens;
    }
    let (macros, rest) = decl::take(tokens, dg);
    if macros.is_empty() {
        return rest;
    }
    splice::run(&macros, rest, dg)
}

fn is_word(t: &Token, word: &str) -> bool {
    matches!(&t.kind, TokKind::Ident(s) if s == word)
}

/// Index of the bracket that closes the one at `open`.
pub(crate) fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, t) in tokens.iter().enumerate().skip(open) {
        match t.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
