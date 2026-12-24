// SPDX-License-Identifier: MPL-2.0
//! Binds the arguments of one call to one signature: named arguments in
//! parameter order, the missing tail filled with copies of the defaults.

use super::sigs::Sig;
use crate::ast::*;
use crate::diag::{did_you_mean, nearest, Diags, Span};

/// What a binding needs besides the call: where new ExprIds come from, where
/// messages go, and how the callee is called in them.
pub(super) struct Site<'a> {
    pub(super) label: String,
    pub(super) span: Span,
    pub(super) next: &'a mut u32,
    pub(super) dg: &'a mut Diags,
}

/// Rewrites `args` to plain positional ones. They stay as written when they
/// already are, or when the call is wrong (reported here or by the type
/// checker, which counts the arguments).
pub(super) fn bind(sig: &Sig, args: &mut Vec<Expr>, mut site: Site) {
    let is_named = |a: &Expr| matches!(a.kind, ExprKind::Named(..));
    let n = sig.names.len();
    let has_named = args.iter().any(is_named);
    let npos = args.iter().take_while(|a| !is_named(a)).count();
    if let Some(bad) = args.iter().skip(npos).find(|a| !is_named(a)) {
        site.dg.error(bad.span, "positional argument after a named one");
        return;
    }
    if npos > n || (!has_named && args.len() == n) {
        return;
    }
    if let Some(slots) = place(sig, args, npos, &mut site) {
        if let Some(out) = fill(sig, slots, has_named, &mut site) {
            *args = out;
        }
    }
}

/// One slot per parameter, holding the written argument (if any).
fn place(sig: &Sig, args: &[Expr], npos: usize, site: &mut Site) -> Option<Vec<Option<Expr>>> {
    let mut slots: Vec<Option<Expr>> = vec![None; sig.names.len()];
    for (slot, a) in slots.iter_mut().zip(&args[..npos]) {
        *slot = Some(a.clone());
    }
    let mut ok = true;
    for a in &args[npos..] {
        let ExprKind::Named(pname, val, nsp) = &a.kind else { continue };
        match sig.names.iter().position(|x| x == pname) {
            None => {
                ok = false;
                let note = match nearest(pname, sig.names.iter().map(|s| s.as_str())) {
                    Some(c) => did_you_mean(&c),
                    None => format!("the parameters are: {}", sig.names.join(", ")),
                };
                let msg = format!("'{}' has no parameter named '{}'", site.label, pname);
                site.dg.error_note(*nsp, msg, note);
            }
            Some(k) if slots[k].is_some() => {
                ok = false;
                let msg = format!("parameter '{}' of '{}' is given twice", pname, site.label);
                site.dg.error(*nsp, msg);
            }
            Some(k) => slots[k] = Some((**val).clone()),
        }
    }
    ok.then_some(slots)
}

fn fill(sig: &Sig, slots: Vec<Option<Expr>>, has_named: bool, site: &mut Site) -> Option<Vec<Expr>> {
    let mut out = Vec::with_capacity(slots.len());
    for (k, slot) in slots.into_iter().enumerate() {
        match (slot, &sig.defaults[k]) {
            (Some(v), _) => out.push(v),
            (None, Some(d)) => {
                let mut c = d.clone();
                crate::mono::renumber_expr(&mut c, site.next);
                out.push(c);
            }
            (None, None) => {
                // a plain call with too few arguments: the type checker reports
                // the count, as it always did
                if has_named {
                    let msg = format!("missing argument '{}' in the call to '{}'", sig.names[k], site.label);
                    site.dg.error(site.span, msg);
                }
                return None;
            }
        }
    }
    Some(out)
}
