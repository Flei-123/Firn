// SPDX-License-Identifier: MPL-2.0
//! `comptime for f in fields_of[T]() { .. }`: one copy of the body per field of
//! `T`, with `f.name` as the field name and `value.(f)` as the field. A token
//! pass after the macros, so `T` has to be declared in the same file.
//! firnc1 twin: `lib/firnc1/reflect.fi`.

use crate::diag::{Diags, Span};
use crate::lexer::{TokKind, Token};
use crate::strings::{LitKind, LitValue};
use crate::macros::closing;

const FIELDS_OF: &str = "fields_of";
const NAME_MEMBER: &str = "name";
/// `comptime for f in fields_of [ T ] ( ) {` up to the opening brace.
const HEADER_LEN: usize = 10;

struct Loop<'a> {
    var: &'a str,
    type_name: &'a str,
    type_span: Span,
    body: &'a [Token],
    /// Index of the token behind the closing brace.
    end: usize,
}

pub(crate) fn unroll(tokens: Vec<Token>, dg: &mut Diags) -> Vec<Token> {
    if !tokens.windows(2).any(|w| starts_loop(&w[0], &w[1])) {
        return tokens;
    }
    let mut out = Vec::with_capacity(tokens.len());
    walk(&tokens, &tokens, &mut out, dg);
    out
}

fn starts_loop(first: &Token, second: &Token) -> bool {
    matches!(first.kind, TokKind::KwComptime) && matches!(second.kind, TokKind::KwFor)
}

fn walk(file: &[Token], input: &[Token], out: &mut Vec<Token>, dg: &mut Diags) {
    let mut at = 0;
    while at < input.len() {
        if at + 1 >= input.len() || !starts_loop(&input[at], &input[at + 1]) {
            out.push(input[at].clone());
            at += 1;
            continue;
        }
        let Some(header) = header(input, at) else {
            dg.error(input[at].span, "comptime for has the form 'comptime for f in fields_of[T]() { .. }'".to_string());
            out.extend_from_slice(&input[at + 1..]);
            return;
        };
        match fields(file, header.type_name) {
            Some(names) => {
                for name in &names {
                    let copy = copy_for(&header, name, dg);
                    walk(file, &copy, out, dg);
                }
            }
            None => {
                let name = header.type_name;
                let msg = format!("fields_of[{name}]: no struct '{name}' is declared in this file");
                dg.error(header.type_span, msg);
            }
        }
        at = header.end;
    }
}

fn header(t: &[Token], at: usize) -> Option<Loop<'_>> {
    let head = t.get(at..at + HEADER_LEN)?;
    let word = |i: usize| match &head[i].kind {
        TokKind::Ident(s) => Some(s.as_str()),
        _ => None,
    };
    let shape = matches!(head[3].kind, TokKind::KwIn)
        && word(4) == Some(FIELDS_OF)
        && matches!(head[5].kind, TokKind::LBracket)
        && matches!(head[7].kind, TokKind::RBracket)
        && matches!(head[8].kind, TokKind::LParen)
        && matches!(head[9].kind, TokKind::RParen);
    let open = at + HEADER_LEN;
    if !shape || !matches!(t.get(open)?.kind, TokKind::LBrace) {
        return None;
    }
    let close = closing(t, open)?;
    Some(Loop { var: word(2)?, type_name: word(6)?, type_span: head[6].span, body: &t[open..=close], end: close + 1 })
}

/// The field names of `struct name { .. }`, in declaration order.
fn fields(file: &[Token], name: &str) -> Option<Vec<String>> {
    let at = file.windows(2).position(|w| {
        matches!(w[0].kind, TokKind::KwStruct) && matches!(&w[1].kind, TokKind::Ident(s) if s == name)
    })?;
    let open = at + file[at..].iter().position(|t| matches!(t.kind, TokKind::LBrace))?;
    let close = closing(file, open)?;
    let mut names = Vec::new();
    let mut depth = 0i32;
    for pair in file[open..=close].windows(2) {
        match pair[0].kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => depth -= 1,
            _ => {}
        }
        // Depth 1 is the struct's own brace, or the token that opened it.
        if let (1, TokKind::Ident(field), TokKind::Colon) = (depth, &pair[0].kind, &pair[1].kind) {
            names.push(field.clone());
        }
    }
    Some(names)
}

/// The body with the loop variable resolved to `field`.
fn copy_for(l: &Loop, field: &str, dg: &mut Diags) -> Vec<Token> {
    let body = l.body;
    let mut out = Vec::with_capacity(body.len());
    let mut at = 0;
    let is_var = |i: usize| matches!(body.get(i).map(|t| &t.kind), Some(TokKind::Ident(s)) if s == l.var);
    let kind_at = |i: usize| body.get(i).map(|t| &t.kind);
    while at < body.len() {
        let token = &body[at];
        let after_dot = at > 0 && matches!(body[at - 1].kind, TokKind::Dot);
        if matches!(token.kind, TokKind::Dot) && matches!(kind_at(at + 1), Some(TokKind::LParen)) && is_var(at + 2)
            && matches!(kind_at(at + 3), Some(TokKind::RParen))
        {
            out.push(token.clone());
            out.push(Token { kind: TokKind::Ident(field.to_string()), ..body[at + 2].clone() });
            at += 4;
        } else if is_var(at) && !after_dot {
            if matches!(kind_at(at + 1), Some(TokKind::Dot))
                && matches!(kind_at(at + 2), Some(TokKind::Ident(m)) if m == NAME_MEMBER)
            {
                at += 3;
            } else {
                dg.error(token.span, only_two_uses(l.var));
                at += 1;
            }
            // Also after the error, so that the parser does not report a hole.
            let value = LitValue::Octets(field.as_bytes().to_vec());
            out.push(Token { kind: TokKind::Str(LitKind::Str, value), ..token.clone() });
        } else if let TokKind::FStr(raw) = &token.kind {
            let text = in_fstring(raw, l.var, field).unwrap_or_else(|| {
                dg.error(token.span, only_two_uses(l.var));
                String::new()
            });
            out.push(Token { kind: TokKind::FStr(text), ..token.clone() });
            at += 1;
        } else {
            out.push(token.clone());
            at += 1;
        }
    }
    out
}

fn only_two_uses(var: &str) -> String {
    format!("'{var}' is a field: only '{var}.name' and 'value.({var})' are available")
}

/// The holes of an f-string: `{f.name}` becomes plain text, `.(f)` the field.
/// `None` when another use of the variable is left.
fn in_fstring(raw: &str, var: &str, field: &str) -> Option<String> {
    let whole = format!("{{{var}.{NAME_MEMBER}}}");
    let member = format!(".({var})");
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let (used, put) = if depth == 0 && rest.starts_with("{{") {
            (2, "{{")
        } else if depth == 0 && rest.starts_with(&whole) {
            (whole.len(), field)
        } else if depth > 0 && rest.starts_with(&member) {
            out.push('.');
            (member.len(), field)
        } else {
            depth = match c {
                '{' => depth + 1,
                '}' => depth.saturating_sub(1),
                _ => depth,
            };
            (c.len_utf8(), &rest[..c.len_utf8()])
        };
        out.push_str(put);
        rest = &rest[used..];
    }
    (!crate::macros::hole_uses(&out, var)).then_some(out)
}
