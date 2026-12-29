// SPDX-License-Identifier: MPL-2.0
//! Reads the top level `macro` declarations and removes them from the stream.

use crate::diag::{Diags, Span};
use crate::lexer::{TokKind, Token};
use crate::parser::continues_line;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Expr,
    Block,
}

pub(super) struct Macro {
    pub name: String,
    pub params: Vec<(String, Kind)>,
    pub body: Vec<Token>,
    /// `breaks[i]`: a statement ends before `body[i]`. The expansion moves all
    /// tokens onto the call line, so line ends have to become `;`.
    pub breaks: Vec<bool>,
}

pub(super) fn take(tokens: Vec<Token>, dg: &mut Diags) -> (Vec<Macro>, Vec<Token>) {
    let mut macros: Vec<Macro> = Vec::new();
    let mut rest = Vec::with_capacity(tokens.len());
    let (mut at, mut depth) = (0, 0i32);
    while at < tokens.len() {
        match tokens[at].kind {
            TokKind::LBrace => depth += 1,
            TokKind::RBrace => depth -= 1,
            _ => {}
        }
        if depth == 0 && starts_declaration(&tokens, at) {
            match parse(&tokens, at) {
                Ok((m, end)) => {
                    register(&mut macros, m, tokens[at + 1].span, dg);
                    at = end;
                    continue;
                }
                Err((span, msg)) => dg.error(span, msg),
            }
        }
        rest.push(tokens[at].clone());
        at += 1;
    }
    (macros, rest)
}

fn register(macros: &mut Vec<Macro>, m: Macro, span: Span, dg: &mut Diags) {
    if macros.iter().any(|o| o.name == m.name) {
        dg.error(span, format!("macro '{}' is already declared", m.name));
        return;
    }
    macros.push(m);
}

fn starts_declaration(t: &[Token], at: usize) -> bool {
    // No line start required: the prelude puts its imports on line 1.
    super::is_word(&t[at], super::KEYWORD)
        && matches!(t.get(at + 1).map(|n| &n.kind), Some(TokKind::Ident(_)))
        && matches!(t.get(at + 2).map(|n| &n.kind), Some(TokKind::LParen))
}

/// The declaration at `at` and the index behind its closing brace.
fn parse(t: &[Token], at: usize) -> Result<(Macro, usize), (Span, String)> {
    let malformed = || {
        (t[at].span, "malformed macro, expected 'macro name(param: expr, param: block) { .. }'".to_string())
    };
    let TokKind::Ident(name) = &t[at + 1].kind else { return Err(malformed()) };
    let close = super::closing(t, at + 2).ok_or_else(malformed)?;
    let params = parameters(&t[at + 3..close]).ok_or_else(malformed)?;
    if !matches!(t.get(close + 1).map(|n| &n.kind), Some(TokKind::LBrace)) {
        return Err(malformed());
    }
    let end = super::closing(t, close + 1).ok_or_else(malformed)?;
    let body = t[close + 2..end].to_vec();
    let breaks = statement_breaks(&body);
    Ok((Macro { name: name.clone(), params, body, breaks }, end + 1))
}

fn parameters(t: &[Token]) -> Option<Vec<(String, Kind)>> {
    t.split(|x| x.kind == TokKind::Comma)
        .filter(|group| !group.is_empty())
        .map(|group| match group {
            [name, colon, kind] if colon.kind == TokKind::Colon => {
                let TokKind::Ident(name) = &name.kind else { return None };
                let kind = if super::is_word(kind, "expr") {
                    Kind::Expr
                } else if super::is_word(kind, "block") {
                    Kind::Block
                } else {
                    return None;
                };
                Some((name.clone(), kind))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn statement_breaks(body: &[Token]) -> Vec<bool> {
    let mut open: Vec<bool> = Vec::new();
    let mut out = Vec::with_capacity(body.len());
    for (i, t) in body.iter().enumerate() {
        // Inside `(..)` and `[..]` a line end means nothing.
        let in_statements = open.last().copied().unwrap_or(true);
        out.push(
            i > 0
                && in_statements
                && t.span.line > body[i - 1].span.line
                && can_end(&body[i - 1].kind)
                && can_start(&t.kind),
        );
        match t.kind {
            TokKind::LBrace => open.push(true),
            TokKind::LParen | TokKind::LBracket => open.push(false),
            TokKind::RBrace | TokKind::RParen | TokKind::RBracket => {
                open.pop();
            }
            _ => {}
        }
    }
    out
}

fn can_end(k: &TokKind) -> bool {
    matches!(
        k,
        TokKind::Ident(_)
            | TokKind::Int(_)
            | TokKind::Float(..)
            | TokKind::FloatF32(_)
            | TokKind::Str(..)
            | TokKind::FStr(_)
            | TokKind::KwTrue
            | TokKind::KwFalse
            | TokKind::KwReturn
            | TokKind::KwBreak
            | TokKind::KwContinue
            | TokKind::RParen
            | TokKind::RBracket
            | TokKind::RBrace
            | TokKind::Question
            | TokKind::PlusPlus
            | TokKind::MinusMinus
    )
}

fn can_start(k: &TokKind) -> bool {
    !continues_line(k)
        && !matches!(
            k,
            TokKind::LBrace
                | TokKind::RBrace
                | TokKind::RParen
                | TokKind::RBracket
                | TokKind::Comma
                | TokKind::Semi
                | TokKind::Question
                | TokKind::KwElse
                | TokKind::KwCatch
        )
}
