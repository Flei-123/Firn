// SPDX-License-Identifier: MPL-2.0
//! Turns one marker loop into the loop the source needs.

use super::source::{builtin_slots, walk_of, Facts, Walk};
use super::{counted, drain, Ids};
use crate::ast::*;

/// Rewrites the marker `s` in place. `false`: the source type is not known yet, `s` is
/// unchanged and has to be visited again.
pub(crate) fn resolve(s: &mut Stmt, facts: &Facts, next_id: &mut u32) -> bool {
    let Stmt::For { start, body, .. } = s else { return true };
    let walk = if builtin_slots(start) > 0 {
        Walk::Counted
    } else {
        walk_of(facts, binds_tuple(body))
    };
    if walk == Walk::Wait {
        return false;
    }
    rewrite(s, walk, next_id);
    true
}

/// For passes that run before types exist (`asyncfn`): the marker as a sequence walk.
pub(crate) fn assume_sequence(mut s: Stmt, next_id: &mut u32) -> Stmt {
    rewrite(&mut s, Walk::Counted, next_id);
    s
}

fn rewrite(s: &mut Stmt, walk: Walk, next_id: &mut u32) {
    let Stmt::For { span, .. } = s else { return };
    let at = *span;
    let Stmt::For { start, body, name_span, span, .. } = std::mem::replace(s, Stmt::Error(at)) else { return };
    let mut ids = Ids(next_id);
    *s = match walk {
        Walk::Next => drain::build(&mut ids, start, None, body, span),
        Walk::Method(m) => drain::build(&mut ids, start, Some(m), body, span),
        Walk::Counted | Walk::Wait => counted::build(&mut ids, start, body, name_span, span),
    };
}

/// Is the loop pattern a tuple? Its binding starts with a hidden `__tup#` temporary.
fn binds_tuple(body: &Block) -> bool {
    matches!(body.stmts.first(), Some(Stmt::Let { name, .. }) if name.starts_with("__tup#"))
}
