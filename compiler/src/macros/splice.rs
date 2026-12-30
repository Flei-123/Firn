// SPDX-License-Identifier: MPL-2.0
//! Replaces each macro call with the body of the macro.

use super::decl::{statement_breaks, Kind, Macro};
use crate::diag::{Diags, Span};
use crate::lexer::{TokKind, Token};

/// Bounds for macros that call themselves.
const MAX_DEPTH: usize = 32;
const MAX_CALLS: usize = 10_000;

pub(super) fn run(macros: &[Macro], input: Vec<Token>, dg: &mut Diags) -> Vec<Token> {
    let mut cx = Splicer { macros, dg, out: Vec::with_capacity(input.len()), calls: 0 };
    cx.walk(&input, 0);
    cx.out
}

struct Splicer<'a> {
    macros: &'a [Macro],
    dg: &'a mut Diags,
    out: Vec<Token>,
    calls: usize,
}

impl<'a> Splicer<'a> {
    fn walk(&mut self, input: &[Token], depth: usize) {
        let mut at = 0;
        while at < input.len() {
            let Some(m) = self.call_at(input, at) else {
                self.out.push(input[at].clone());
                at += 1;
                continue;
            };
            let Some(close) = super::closing(input, at + 1) else {
                self.out.extend_from_slice(&input[at..]);
                return;
            };
            self.one_call(m, input[at].span, &input[at + 2..close], depth);
            at = close + 1;
        }
    }

    fn call_at(&mut self, t: &[Token], at: usize) -> Option<&'a Macro> {
        let TokKind::Ident(name) = &t[at].kind else { return None };
        let macros = self.macros;
        let m = macros.iter().find(|m| m.name == *name)?;
        if !matches!(t.get(at + 1).map(|n| &n.kind), Some(TokKind::LParen)) {
            return None;
        }
        match at.checked_sub(1).map(|i| &t[i].kind) {
            Some(TokKind::Dot) => None,
            Some(TokKind::KwFn) => {
                self.dg.error(t[at].span, format!("macro '{}' has the same name as a function", name));
                None
            }
            _ => Some(m),
        }
    }

    fn one_call(&mut self, m: &Macro, call: Span, args: &[Token], depth: usize) {
        self.calls += 1;
        if depth >= MAX_DEPTH || self.calls > MAX_CALLS {
            if self.calls <= MAX_CALLS + 1 {
                self.dg.error(call, format!("macro '{}' expands without end", m.name));
            }
            self.calls = MAX_CALLS + 1;
            return;
        }
        let args = arguments(args);
        if args.len() != m.params.len() {
            let msg = format!("macro '{}' expects {} arguments, found {}", m.name, m.params.len(), args.len());
            self.dg.error(call, msg);
            return;
        }
        for (arg, (param, kind)) in args.iter().zip(&m.params) {
            if *kind == Kind::Block && !is_block(arg) {
                let msg = format!("macro '{}': the argument for '{}' must be a block", m.name, param);
                self.dg.error(call, msg);
                return;
            }
        }
        let body = self.instantiate(m, call, &args);
        self.walk(&body, depth + 1);
    }

    fn instantiate(&mut self, m: &Macro, call: Span, args: &[Vec<Token>]) -> Vec<Token> {
        let locals = bound_names(m);
        let suffix = format!("__m{}", self.calls);
        let mut out = Vec::with_capacity(m.body.len());
        for (i, t) in m.body.iter().enumerate() {
            if m.breaks[i] {
                out.push(at_call(TokKind::Semi, call));
            }
            match &t.kind {
                TokKind::Ident(name) if is_name_use(&m.body, i) => {
                    if let Some(p) = m.params.iter().position(|(p, _)| p == name) {
                        out.extend(argument(&args[p], m.params[p].1, call));
                        continue;
                    }
                    let kind = match locals.contains(name) {
                        true => TokKind::Ident(format!("{}{}", name, suffix)),
                        false => t.kind.clone(),
                    };
                    out.push(at_call(kind, call));
                }
                TokKind::FStr(raw) => {
                    if let Some((p, _)) = m.params.iter().find(|(p, _)| hole_uses(raw, p)) {
                        let msg = format!("macro '{}': parameter '{}' cannot be used inside an f-string", m.name, p);
                        self.dg.error(call, msg);
                    }
                    let text = locals.iter().fold(raw.clone(), |s, n| rename_in_holes(&s, n, &suffix));
                    out.push(at_call(TokKind::FStr(text), call));
                }
                _ => out.push(at_call(t.kind.clone(), call)),
            }
        }
        out
    }
}

fn at_call(kind: TokKind, span: Span) -> Token {
    Token { kind, span, char_literal: false }
}

fn is_block(arg: &[Token]) -> bool {
    arg.first().is_some_and(|t| t.kind == TokKind::LBrace) && super::closing(arg, 0) == Some(arg.len() - 1)
}

/// The tokens between the parentheses of a call, split at its commas.
fn arguments(t: &[Token]) -> Vec<Vec<Token>> {
    let mut out = Vec::new();
    let mut current = Vec::new();
    let mut depth = 0i32;
    for tok in t {
        match tok.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => depth -= 1,
            TokKind::Comma if depth == 0 => {
                out.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(tok.clone());
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// A block keeps its own positions, so errors inside it point into it. An
/// expression is one operand: more than one token gets parentheses.
fn argument(arg: &[Token], kind: Kind, call: Span) -> Vec<Token> {
    if kind == Kind::Block {
        return arg.to_vec();
    }
    let mut out = arg.to_vec();
    if arg.iter().any(|t| t.span.line != call.line) {
        let breaks = statement_breaks(arg);
        out = Vec::with_capacity(arg.len());
        for (i, t) in arg.iter().enumerate() {
            if breaks[i] {
                out.push(at_call(TokKind::Semi, call));
            }
            out.push(Token { span: call, ..t.clone() });
        }
    }
    if out.len() > 1 {
        out.insert(0, at_call(TokKind::LParen, call));
        out.push(at_call(TokKind::RParen, call));
    }
    out
}

/// False for `.name` and for a field label `{ name: .. }`.
fn is_name_use(body: &[Token], i: usize) -> bool {
    let prev = i.checked_sub(1).map(|p| &body[p].kind);
    let label = matches!(body.get(i + 1).map(|n| &n.kind), Some(TokKind::Colon))
        && matches!(prev, Some(TokKind::LBrace | TokKind::Comma));
    !label && !matches!(prev, Some(TokKind::Dot))
}

/// Names the body binds itself (`let`, `var`, `for`). They are renamed per
/// call so that they never capture a name of the caller.
fn bound_names(m: &Macro) -> Vec<String> {
    let mut out = Vec::new();
    for pair in m.body.windows(2) {
        if !matches!(pair[0].kind, TokKind::KwLet | TokKind::KwVar | TokKind::KwFor) {
            continue;
        }
        if let TokKind::Ident(name) = &pair[1].kind {
            let param = m.params.iter().any(|(p, _)| p == name);
            if !param && !out.contains(name) {
                out.push(name.clone());
            }
        }
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte offsets of `name` as a whole word inside the `{..}` holes of an f-string.
fn hole_positions(raw: &str, name: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut chars = raw.char_indices().peekable();
    let mut prev = ' ';
    while let Some((i, c)) = chars.next() {
        match c {
            '{' if depth == 0 && chars.peek().is_some_and(|n| n.1 == '{') => {
                chars.next();
            }
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {
                let whole = !is_word_char(prev) && prev != '.' && raw[i..].starts_with(name);
                if depth > 0 && whole && !raw[i + name.len()..].starts_with(is_word_char) {
                    out.push(i);
                }
            }
        }
        prev = c;
    }
    out
}

pub(crate) fn hole_uses(raw: &str, name: &str) -> bool {
    !hole_positions(raw, name).is_empty()
}

fn rename_in_holes(raw: &str, name: &str, suffix: &str) -> String {
    let mut out = raw.to_string();
    for at in hole_positions(raw, name).into_iter().rev() {
        out.insert_str(at + name.len(), suffix);
    }
    out
}
