// SPDX-License-Identifier: MPL-2.0
//! Which functions the race check depends on: those that touch a watched static or start
//! or join a thread, themselves or through a call. A lock alone counts for nothing, it
//! only protects what happens between `lock` and `unlock` of the same function.
//!
//! A partial check (`recheck/`) leaves the verdict of the last full run in place as long
//! as no such function changes.

use super::walk;
use crate::ast::{Expr, ExprKind, FnDecl, Program};
use crate::callgraph::CallGraph;
use crate::fx::HashSet;
use crate::recheck::{self, Topic};
use crate::refparam::walk_exprs;

/// Notes the functions of a full run, and asks for one when a partial run has to look closer.
pub(super) fn note(prog: &Program, calls: &CallGraph, statics: &HashSet<&str>) {
    let mut shares = vec![false; prog.funcs.len()];
    for group in &calls.groups {
        let own = group.iter().any(|&i| on_its_own(&prog.funcs[i], statics));
        let through_call = group.iter().flat_map(|&i| &calls.callees[i]).any(|&callee| shares[callee]);
        group.iter().for_each(|&i| shares[i] = own || through_call);
    }
    for (f, shares) in prog.funcs.iter().zip(shares) {
        let shared_before = !recheck::fact(Topic::Shares, &f.name).is_empty();
        if f.has_body() && (shares || shared_before) {
            recheck::want_full("the race check follows the whole program");
        }
        recheck::note(Topic::Shares, &f.name, || if shares { vec![1] } else { Vec::new() });
    }
}

fn on_its_own(f: &FnDecl, statics: &HashSet<&str>) -> bool {
    if f.passed() {
        return !recheck::fact(Topic::Shares, &f.name).is_empty();
    }
    let mut found = walk::starts_or_joins(&f.name);
    walk_exprs(&f.body, &mut |e: &Expr| {
        found |= match &e.kind {
            ExprKind::Ident(name) => statics.contains(name.as_str()),
            ExprKind::Call(name, ..) => walk::starts_or_joins(name),
            _ => false,
        }
    });
    found
}
