// SPDX-License-Identifier: MPL-2.0
//! `for` over a value: see `README.md` of this folder.
//!
//! The marker is a `Stmt::For` named `__over#L_C` whose `start` is the source. Its body
//! begins with the bindings of the loop pattern, written against the placeholders
//! `__item0#` (and `__item1#` for `enumerate` / `zip`); the rewrite replaces only those.
//! Every other pass can treat the marker as an ordinary loop. `#` keeps the names out of
//! reach of source text.

/// Name prefix of the hidden iterator of a draining loop; the borrow check reports
/// a change of what it looks into as a change during the walk.
pub(crate) const ITERATOR: &str = "__it#";

mod adapt;
mod check;
mod counted;
mod drain;
mod head;
mod resolve;
mod source;

pub(crate) use adapt::{is_adapter, wrap};
pub(crate) use check::take_sources;
pub(crate) use head::{over_name, over_pattern, range_value};
pub(crate) use resolve::{assume_sequence, resolve};
pub(crate) use source::{walked_mut, Facts, Source};

use crate::ast::{Block, Expr, ExprKind, Stmt};
use crate::diag::Span;

const MARKER: &str = "__over#";
const ITEM: &str = "__item";

pub(crate) fn is_marker(name: &str) -> bool {
    name.starts_with(MARKER)
}

fn is_item(name: &str) -> bool {
    name.starts_with(ITEM) && name.contains('#')
}

fn item_name(slot: usize, at: Span) -> String {
    format!("{}{}#{}_{}", ITEM, slot, at.line, at.col)
}

/// Fresh expression ids (the type tables are keyed by id).
struct Ids<'a>(&'a mut u32);

impl Ids<'_> {
    fn mk(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = *self.0;
        *self.0 += 1;
        Expr { id, span, kind }
    }

    fn name(&mut self, span: Span, name: &str) -> Expr {
        self.mk(span, ExprKind::Ident(name.to_string()))
    }
}

/// Replaces the placeholder of `slot` in the pattern bindings at the head of the body.
fn fill_item(body: &mut Block, slot: usize, value: &mut dyn FnMut() -> Expr) {
    let prefix = format!("{}{}#", ITEM, slot);
    for s in body.stmts.iter_mut() {
        if let Stmt::Let { init, .. } = s {
            if matches!(&init.kind, ExprKind::Ident(n) if n.starts_with(&prefix)) {
                *init = value();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Gate against the old special paths: the parsers only leave a marker. A loop over
    /// elements is built where the type of its source is known (`forloop`, `forcount.fi`).
    #[test]
    fn parsers_build_no_element_loop_of_their_own() {
        let parsers = [include_str!("../parser.rs"), include_str!("../../../lib/firnc1/parser.fi")];
        for source in parsers {
            assert!(!source.contains("__each_len") && !source.contains("foreach::LEN"));
        }
    }
}
