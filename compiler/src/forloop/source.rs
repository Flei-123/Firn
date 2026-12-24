// SPDX-License-Identifier: MPL-2.0
//! How is a source walked? Decided by its type, with the methods found by name like the
//! operators (`docs/OPERATORS.md`); no interface is required.

use crate::ast::{Expr, ExprKind, TypeExpr};
use crate::fx::HashMap;

const NEXT: &str = "next";
const ITER: &str = "iter";
const PAIRS: &str = "pairs";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Walk {
    /// arrays, `Vec`, `str`, `enumerate(..)`, `zip(..)`: a counting loop
    Counted,
    /// the source has `next` itself
    Next,
    /// the source hands out an iterator through this method
    Method(&'static str),
    /// the type is not known yet
    Wait,
}

/// The type of a source, seen through one pointer or reference.
#[derive(Clone)]
pub(crate) enum Source {
    Struct(String),
    /// arrays and everything that cannot be walked at all
    Other,
    Unknown,
}

impl Source {
    pub(crate) fn of(t: &TypeExpr) -> Source {
        match t {
            TypeExpr::Named(n, _) => Source::Struct(n.clone()),
            _ => Source::Other,
        }
    }
}

/// What the pass that resolves knows about the program.
pub(crate) struct Facts<'a> {
    pub(crate) source: Source,
    /// result type per function name
    pub(crate) returns: &'a HashMap<String, TypeExpr>,
    /// instantiated `Vec__..` names with their element types
    pub(crate) vecs: &'a HashMap<String, TypeExpr>,
    /// no further round will bring new knowledge
    pub(crate) last: bool,
}

/// How many items the built-in heads `enumerate(a)` / `zip(a, b)` yield per round; 0 = neither.
pub(crate) fn builtin_slots(source: &Expr) -> usize {
    match &source.kind {
        ExprKind::Call(n, a, _) if n == "enumerate" && a.len() == 1 => 2,
        ExprKind::Call(n, a, _) if n == "zip" && a.len() == 2 => 2,
        _ => 0,
    }
}

/// The expressions that are walked: the source, or the arguments of `enumerate` / `zip`.
pub(crate) fn walked_mut(source: &mut Expr) -> Vec<&mut Expr> {
    if builtin_slots(source) == 0 {
        return vec![source];
    }
    match &mut source.kind {
        ExprKind::Call(_, args, _) => args.iter_mut().collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn walk_of(facts: &Facts, tuple_pattern: bool) -> Walk {
    let unknown = if facts.last { Walk::Counted } else { Walk::Wait };
    let name = match &facts.source {
        Source::Struct(name) => name,
        Source::Other => return Walk::Counted,
        Source::Unknown => return unknown,
    };
    // a sequence first: a `Vec` may have `iter` as a method, `for x in v` stays a counting loop
    if facts.vecs.contains_key(name) || name == crate::strtype::NAME {
        return Walk::Counted;
    }
    if yields_option(facts, name, NEXT) {
        return Walk::Next;
    }
    // a method that is made on call (`Map.iter`) is only known as a template of the base
    let base = crate::sema_generic::instantiation(name).map(|i| i.base);
    let has = |m: &str| {
        let templated = |b: &String| crate::sema_generic::generic_method_keys(m).contains(&crate::impls::fn_name(b, m));
        facts.returns.contains_key(&crate::impls::fn_name(name, m)) || base.as_ref().is_some_and(templated) || templated(name)
    };
    if tuple_pattern && has(PAIRS) {
        return Walk::Method(PAIRS);
    }
    if has(ITER) {
        return Walk::Method(ITER);
    }
    // an instance made in this round gets its methods only with the next expansion
    if crate::sema_generic::instantiation(name).is_some() {
        return unknown;
    }
    Walk::Counted
}

fn yields_option(facts: &Facts, owner: &str, method: &str) -> bool {
    matches!(
        facts.returns.get(&crate::impls::fn_name(owner, method)),
        Some(TypeExpr::Named(r, _)) if r.starts_with("Option__")
    )
}
