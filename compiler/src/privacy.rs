// SPDX-License-Identifier: MPL-2.0
//! `priv` fields and methods: usable only in the file that declares them.
//!
//! The parser records the declaration positions; the checker learns which field
//! or function they belong to and compares the file of every use.

use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};
use crate::lexer::TokKind;
use crate::parser::Parser;
use std::cell::RefCell;

const KEYWORD: &str = "priv";

#[derive(Default)]
struct Registry {
    declarations: HashSet<(u32, u32, u32)>,
    /// (struct, field) -> declaring file
    fields: HashMap<(String, String), u32>,
    /// function -> declaring file
    methods: HashMap<String, u32>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

fn key(at: Span) -> (u32, u32, u32) {
    (at.file, at.line, at.col)
}

/// Is the current token the modifier (and not a field of that name)?
pub(crate) fn at_priv(p: &Parser) -> bool {
    let TokKind::Ident(word) = p.kind() else { return false };
    let next = p.toks.get(p.pos + 1).map(|t| &t.kind);
    word == KEYWORD && matches!(next, Some(TokKind::Ident(_) | TokKind::KwFn))
}

/// Takes `priv` if it stands here.
pub(crate) fn eat(p: &mut Parser) -> bool {
    let there = at_priv(p);
    if there {
        p.bump();
    }
    there
}

/// The declaration at `at` (field name or `fn` keyword) is private.
pub(crate) fn declare(at: Span) {
    REGISTRY.with(|r| r.borrow_mut().declarations.insert(key(at)));
}

fn is_declared(r: &Registry, at: Span) -> bool {
    r.declarations.contains(&key(at))
}

pub(crate) fn note_field(owner: &str, field: &str, declared_at: Span) {
    REGISTRY.with(|r| {
        let r = &mut *r.borrow_mut();
        if is_declared(r, declared_at) {
            r.fields.insert((owner.to_string(), field.to_string()), declared_at.file);
        }
    });
}

pub(crate) fn note_method(function: &str, declared_at: Span) {
    REGISTRY.with(|r| {
        let r = &mut *r.borrow_mut();
        if is_declared(r, declared_at) {
            r.methods.insert(function.to_string(), declared_at.file);
        }
    });
}

pub(crate) fn check_field(dg: &mut Diags, owner: &str, field: &str, used_at: Span) {
    let home = REGISTRY.with(|r| r.borrow().fields.get(&(owner.to_string(), field.to_string())).copied());
    if home.is_some_and(|file| file != used_at.file) {
        dg.error(used_at, format!("field '{}' of '{}' is private", field, owner));
    }
}

/// A static method is called directly by the name of its function, `Owner__method`.
pub(crate) fn check_function(dg: &mut Diags, function: &str, used_at: Span) {
    if let Some((owner, method)) = function.rsplit_once("__") {
        check_method(dg, function, &format!("{}.{}", owner, method), used_at);
    }
}

pub(crate) fn check_method(dg: &mut Diags, function: &str, shown: &str, used_at: Span) {
    let home = REGISTRY.with(|r| r.borrow().methods.get(function).copied());
    if home.is_some_and(|file| file != used_at.file) {
        dg.error(used_at, format!("method '{}' is private", shown));
    }
}
