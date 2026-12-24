// SPDX-License-Identifier: MPL-2.0
//! The one pattern representation of `match`, `if let`, `while let`,
//! `let .. else`, `let` and `for` heads (SPEC 6.3).
//!
//! Twin: the `MU_*` nodes of lib/firnc1/pattern.fi.

use crate::match_seq::{Rest, SeqShape};
use crate::diag::Span;

/// The only constructor of tuples and structs; no source enum can be called like this.
pub(crate) const PLAIN: &str = "()";
/// The constructors of an optional value (a struct with `has` and `val`).
pub(crate) const SOME: &str = "Some";
pub(crate) const NONE: &str = "None";

#[derive(Clone, Debug)]
pub(crate) enum Pattern {
    /// `_`
    Wild(Span),
    /// `x` binds the whole value. The type check turns it into `Int`/`Bool`
    /// if `x` names a constant (as in Rust), and into `None` on an option.
    Bind(String, Span),
    /// `module.NAME`, a qualified constant; gone after the type check.
    Const(String, Span),
    Int(i128, Span),
    Bool(bool, Span),
    /// `lo..hi` (half open) or `lo..=hi` (inclusive)
    Range { lo: i128, hi: i128, inclusive: bool, span: Span },
    /// `"text"`
    Text(Vec<u8>, Span),
    /// A constructor: `E::V(..)`, `Some(..)`, and -- after the type check --
    /// every tuple and struct pattern (`vname == PLAIN`, one sub per field).
    Variant { ename: Option<String>, vname: String, subs: Vec<Pattern>, span: Span },
    /// `(p, q, ..)`; only until the type check.
    Tuple(Vec<Pattern>, Span),
    /// `Name { a, b: p, .. }`; only until the type check.
    Struct { name: String, fields: Vec<(String, Pattern)>, rest: bool, span: Span },
    /// `[p, q, .., r]` over an array or `Vec`; `items` holds what stands around
    /// the `..`, `shape` is filled by the type check (match_seq.rs).
    Seq { items: Vec<Pattern>, rest: Option<Rest>, shape: Option<SeqShape>, span: Span },
    /// `name @ pattern`
    At { name: String, sub: Box<Pattern>, span: Span },
    /// `A | B | C`, only at the top of an arm and without bindings.
    Or(Vec<Pattern>, Span),
}

impl Pattern {
    pub(crate) fn span(&self) -> Span {
        match self {
            Pattern::Wild(s)
            | Pattern::Bind(_, s)
            | Pattern::Const(_, s)
            | Pattern::Int(_, s)
            | Pattern::Bool(_, s)
            | Pattern::Text(_, s)
            | Pattern::Tuple(_, s)
            | Pattern::Or(_, s) => *s,
            Pattern::Range { span, .. }
            | Pattern::Variant { span, .. }
            | Pattern::Struct { span, .. }
            | Pattern::Seq { span, .. }
            | Pattern::At { span, .. } => *span,
        }
    }

    /// The direct sub-patterns.
    pub(crate) fn children(&self) -> Vec<&Pattern> {
        match self {
            Pattern::Variant { subs, .. } | Pattern::Tuple(subs, _) | Pattern::Or(subs, _) => subs.iter().collect(),
            Pattern::Struct { fields, .. } => fields.iter().map(|f| &f.1).collect(),
            Pattern::Seq { items, .. } => items.iter().collect(),
            Pattern::At { sub, .. } => vec![sub],
            _ => Vec::new(),
        }
    }

    /// `children` for passes that rewrite the pattern.
    pub(crate) fn children_mut(&mut self) -> Vec<&mut Pattern> {
        match self {
            Pattern::Variant { subs, .. } | Pattern::Tuple(subs, _) | Pattern::Or(subs, _) => subs.iter_mut().collect(),
            Pattern::Struct { fields, .. } => fields.iter_mut().map(|f| &mut f.1).collect(),
            Pattern::Seq { items, .. } => items.iter_mut().collect(),
            Pattern::At { sub, .. } => vec![sub],
            _ => Vec::new(),
        }
    }

    /// Does the pattern match every value of its type?
    pub(crate) fn is_irrefutable(&self) -> bool {
        match self {
            Pattern::Wild(_) | Pattern::Bind(..) => true,
            Pattern::Or(alts, _) => alts.iter().any(Pattern::is_irrefutable),
            Pattern::Seq { items, rest, shape, .. } => {
                crate::match_seq::length_always_fits(items.len(), rest, shape)
                    && items.iter().all(Pattern::is_irrefutable)
            }
            Pattern::Tuple(..) | Pattern::Struct { .. } | Pattern::At { .. } => {
                self.children().iter().all(|p| p.is_irrefutable())
            }
            Pattern::Variant { vname, .. } => vname == PLAIN && self.children().iter().all(|p| p.is_irrefutable()),
            _ => false,
        }
    }

    /// The alternatives of a top-level pattern (`A | B` -> [A, B]; any other
    /// pattern -> [itself]).
    pub(crate) fn alternatives(&self) -> Vec<&Pattern> {
        match self {
            Pattern::Or(alts, _) => alts.iter().collect(),
            p => vec![p],
        }
    }

    /// Every name the pattern introduces, with its position.
    pub(crate) fn bindings<'a>(&'a self, out: &mut Vec<(&'a str, Span)>) {
        match self {
            Pattern::Bind(name, span) => out.push((name, *span)),
            Pattern::At { name, span, .. } => out.push((name, *span)),
            Pattern::Seq { rest: Some(Rest { name: Some((name, span)), .. }), .. } => out.push((name, *span)),
            _ => {}
        }
        for child in self.children() {
            child.bindings(out);
        }
    }

    /// Position of the first name the pattern introduces.
    pub(crate) fn binds(&self) -> Option<Span> {
        let mut names = Vec::new();
        self.bindings(&mut names);
        names.first().map(|n| n.1)
    }
}
