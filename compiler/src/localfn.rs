// SPDX-License-Identifier: MPL-2.0
//! `fn` inside a function body, and `_ = e`.
//!
//! A local function captures nothing, so it is an ordinary top level function
//! under a hidden name; references inside the enclosing block are renamed.

use crate::ast::{Block, FnDecl, Program, Stmt};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

const DISCARD: &str = "_";

#[derive(Default)]
pub(crate) struct LocalFns {
    /// (name in the source, name of the lifted function), innermost last
    visible: Vec<(String, String)>,
    lifted: Vec<FnDecl>,
}

impl LocalFns {
    /// Scope mark of a block; `release` forgets what was declared after it.
    pub(crate) fn mark(&self) -> usize {
        self.visible.len()
    }

    /// The visible names, for the sub parser of an f-string hole.
    pub(crate) fn names_only(&self) -> LocalFns {
        LocalFns { visible: self.visible.clone(), lifted: Vec::new() }
    }

    pub(crate) fn release(&mut self, mark: usize) {
        self.visible.truncate(mark);
    }

    fn lookup(&self, name: &str) -> Option<&str> {
        self.visible.iter().rev().find(|(n, _)| n == name).map(|(_, full)| full.as_str())
    }

    pub(crate) fn resolve(&self, name: String) -> String {
        match self.lookup(&name) {
            Some(full) => full.to_string(),
            None => name,
        }
    }
}

/// Moves the lifted functions into the program, in front of the function that declares them.
pub(crate) fn drain(p: &mut Parser, prog: &mut Program) {
    prog.funcs.append(&mut p.local_fns.lifted);
}

/// A local variable must not hide a local function: the references are already renamed.
pub(crate) fn reject_shadow(p: &mut Parser, name: &str, at: Span) {
    if p.local_fns.lookup(name).is_some() {
        p.dg.error(at, format!("'{}' is already the name of a local function", name));
    }
}

fn next_kind<'a>(p: &'a Parser<'_>) -> Option<&'a TokKind> {
    p.toks.get(p.pos + 1).map(|t| &t.kind)
}

/// The statements this module owns; `None` = something else starts here.
pub(crate) fn hook_stmt(p: &mut Parser) -> Option<Stmt> {
    match p.kind() {
        TokKind::KwFn if matches!(next_kind(p), Some(TokKind::Ident(_))) => Some(local_fn(p)),
        TokKind::Ident(w) if w == DISCARD && matches!(next_kind(p), Some(TokKind::Assign)) => Some(discard(p)),
        _ => None,
    }
}

fn discard(p: &mut Parser) -> Stmt {
    let start = p.bump(); // `_`
    p.bump(); // `=`
    let value = p.expr();
    let span = Parser::join(start, value.span);
    p.end_stmt();
    let inner = Stmt::Let { name: DISCARD.to_string(), mutable: false, ty: None, init: value, span };
    // its own block: every `_ =` is a new binding
    Stmt::Block(Block { stmts: vec![inner], span, end: span })
}

fn local_fn(p: &mut Parser) -> Stmt {
    let at = p.span();
    let empty = Stmt::Block(Block { stmts: Vec::new(), span: at, end: at });
    let Some(TokKind::Ident(name)) = next_kind(p).cloned() else { return empty };
    if matches!(p.toks.get(p.pos + 2).map(|t| &t.kind), Some(TokKind::LBracket)) {
        p.dg.error(at, "a local function takes no type parameters".to_string());
    }
    // visible before the body is parsed, so that it can call itself
    let full = format!("local_{}_{}_{}", at.line, at.col, name);
    p.local_fns.visible.push((name, full.clone()));
    let mut parsed = Program::default();
    p.fn_decl(&mut parsed);
    // what was lifted out of its own body comes first and has its name already
    if let Some(own) = parsed.funcs.last_mut() {
        own.name = full;
    }
    p.local_fns.lifted.append(&mut parsed.funcs);
    empty
}
