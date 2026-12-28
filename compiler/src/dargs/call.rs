// SPDX-License-Identifier: MPL-2.0
//! Which signature a call reaches, decided without the type checker (r705:
//! with its answer, in the late run).

use super::bind::{bind, Site};
use super::sigs::{needs_fill, pick_method, Pick, Sig};
use super::{walk, Cx};
use crate::ast::*;
use crate::diag::Span;
use crate::impls;

enum Target<'a> {
    Plain(&'a Sig),
    /// `Type.function(..)`: the first argument is the type name, not a value
    Static(&'a Sig, String),
    /// nothing to do here: already positional, or resolved later
    Leave,
    /// no signature is known for this call
    Unknown,
    /// r705: only the receiver type tells
    Defer,
}

pub(super) fn call(cx: &mut Cx, e: &mut Expr) {
    let span = e.span;
    let ExprKind::Call(name, args, _) = &mut e.kind else { return };
    for a in args.iter_mut() {
        walk::expr(cx, a);
    }
    let recv = args.first().map(|a| a.id);
    if cx.late.is_some() && !recv.is_some_and(|r| cx.late_set.contains(&r)) {
        return; // second run: only the calls the first run left
    }
    let has_named = args.iter().any(|a| matches!(a.kind, ExprKind::Named(..)));
    let table = cx.table;
    match target(cx, table, name, args, has_named, span) {
        Target::Plain(sig) => {
            let label = pretty(name);
            bind(sig, args, Site { label, span, next: &mut cx.next, dg: cx.dg });
        }
        Target::Static(sig, full) => {
            let ty = args.remove(0);
            let label = pretty(&full);
            bind(sig, args, Site { label, span, next: &mut cx.next, dg: cx.dg });
            args.insert(0, ty);
        }
        Target::Leave => {}
        Target::Unknown => {
            if has_named {
                cx.dg.error_note(
                    span,
                    format!("named arguments are not supported for the call to '{}'", pretty(name)),
                    "they work on functions and methods known by name, not on function values",
                );
            }
        }
        Target::Defer => cx.pending.extend(recv),
    }
}

fn target<'a>(cx: &mut Cx, table: &'a super::sigs::Table, name: &str, args: &[Expr], has_named: bool, span: Span) -> Target<'a> {
    let Some(method) = impls::method_name(name) else {
        return table.fns.get(name).map_or(Target::Unknown, Target::Plain);
    };
    if let Some(ExprKind::Ident(ty)) = args.first().map(|a| &a.kind) {
        let canon = crate::types::canon_name(ty);
        let full = impls::fn_name(canon, method);
        match table.fns.get(&full) {
            Some(sig) if table.types.contains(canon) => return Target::Static(sig, full),
            _ => {}
        }
    }
    // methods with their own type parameters are not in the table: they are
    // bound once their receiver is typed (`bind_method`)
    let generic = !crate::sema_generic::generic_method_keys(method).is_empty();
    if cx.late.is_some() {
        return resolved_target(cx, table, method, args, generic, span);
    }
    let Some(candidates) = table.methods.get(method) else {
        return if generic { Target::Leave } else { Target::Unknown };
    };
    let pick = pick_method(candidates, args.len(), has_named);
    if !matches!(pick, Pick::Unchanged) {
        crate::recheck::doubt("defaults of a method chosen by its name among all types");
    }
    match pick {
        Pick::Unchanged => Target::Leave,
        _ if generic && !has_named && !needs_fill(candidates, args.len()) => Target::Leave,
        _ if generic => Target::Defer,
        Pick::One(s) => Target::Plain(s),
        Pick::Ambiguous => Target::Defer,
    }
}

fn resolved_target<'a>(cx: &mut Cx, table: &'a super::sigs::Table, method: &str, args: &[Expr], generic: bool, span: Span) -> Target<'a> {
    let recv = args.first().map(|a| a.id);
    let full = recv.and_then(|r| cx.late.and_then(|l| l.get(&r)));
    match full.and_then(|f| table.fns.get(f)) {
        Some(s) => Target::Plain(s),
        None if generic => Target::Leave,
        None if cx.last => {
            cx.dg.error_note(
                span,
                format!("the method '{}' needs default or named arguments but its receiver type is unknown", method),
                "give the receiver a clear type or pass every argument",
            );
            Target::Leave
        }
        None => Target::Defer,
    }
}

/// The source spelling of a mangled name (`mod__f` -> `mod.f`).
fn pretty(n: &str) -> String {
    if let Some(m) = impls::method_name(n) {
        return m.to_string();
    }
    n.replacen("__", ".", 1)
}
