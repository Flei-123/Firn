// SPDX-License-Identifier: MPL-2.0
//! The signatures a call can be bound to, and the choice between methods of
//! the same name.

use crate::ast::*;
use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};

#[derive(Clone)]
pub(super) struct Sig {
    pub(super) names: Vec<String>,
    pub(super) defaults: Vec<Option<Expr>>,
}

impl Sig {
    pub(super) fn of(params: &[Param]) -> Sig {
        Sig {
            names: params.iter().map(|p| p.name.clone()).collect(),
            defaults: params.iter().map(|p| p.default.clone()).collect(),
        }
    }

    /// Would a call with `nargs` positional arguments get a default appended?
    fn fills(&self, nargs: usize) -> bool {
        self.defaults.get(nargs).is_some_and(Option::is_some)
    }
}

#[derive(Default)]
pub(super) struct Table {
    /// by final function name
    pub(super) fns: crate::fntable::FnMap<Sig>,
    /// r704: by bare method name (`x.m(..)` does not know the receiver type
    /// here): every function whose first parameter is `self`
    pub(super) methods: HashMap<String, Vec<Sig>>,
    /// names that may stand in front of the dot of `Type.function(..)`
    pub(super) types: HashSet<String>,
}

impl Table {
    pub(super) fn of(prog: &Program) -> Table {
        let mut t = Table::default();
        t.types.extend(prog.structs.iter().map(|s| s.name.clone()));
        for f in &prog.funcs {
            let sig = Sig::of(&f.params);
            if f.params.first().is_some_and(|p| p.name == "self") {
                if let Some(i) = f.name.rfind(crate::impls::SEP) {
                    t.types.insert(f.name[..i].to_string());
                    t.methods.entry(f.name[i + 2..].to_string()).or_default().push(sig.clone());
                }
            }
            t.fns.insert(f.name.clone(), sig);
        }
        t
    }
}

pub(super) enum Pick<'a> {
    One(&'a Sig),
    /// Nothing to fill in or reorder: leave it to the type checker.
    Unchanged,
    Ambiguous,
}

/// Which method signature a call `x.m(..)` (receiver counted as argument)
/// uses when the receiver type is not known here: one candidate is it. Several
/// need no choice when no candidate would get a default appended, and are
/// accepted by name only when none has a default and all have the same
/// parameter names. Otherwise the receiver type decides.
/// Twin: `dargs_pick` in lib/firnc1/mono.fi.
pub(super) fn pick_method<'a>(v: &'a [Sig], nargs: usize, has_named: bool) -> Pick<'a> {
    let first = &v[0];
    if v.len() == 1 {
        return Pick::One(first);
    }
    if !has_named && !needs_fill(v, nargs) {
        return Pick::Unchanged;
    }
    let plain = v.iter().all(|s| s.names == first.names && s.defaults.iter().all(Option::is_none));
    if plain {
        return Pick::One(first);
    }
    Pick::Ambiguous
}

pub(super) fn needs_fill(v: &[Sig], nargs: usize) -> bool {
    v.iter().any(|s| s.fills(nargs))
}

/// A default must be a constant expression: literals, `const` names, unary
/// and binary operators, casts, `size_of[..]()`.
pub(super) fn check_const(e: &Expr, consts: &HashSet<String>, dg: &mut Diags) {
    let bad = |dg: &mut Diags, sp: Span| {
        dg.error_note(
            sp,
            "a default value must be a constant expression",
            "use literals, `const` names, operators and casts; no calls and no variables",
        );
    };
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Float(..) | ExprKind::FloatF32(_) => {}
        ExprKind::Text(_, _) => {}
        ExprKind::Ident(n) => {
            if !consts.contains(n) {
                bad(dg, e.span);
            }
        }
        ExprKind::Unary(op, a) => {
            if matches!(op, UnOp::Neg | UnOp::Not | UnOp::BitNot) {
                check_const(a, consts, dg);
            } else {
                bad(dg, e.span);
            }
        }
        ExprKind::Binary(_, a, b) => {
            check_const(a, consts, dg);
            check_const(b, consts, dg);
        }
        ExprKind::Cast(a, _) => check_const(a, consts, dg),
        ExprKind::Call(n, args, _) if args.is_empty() && n.starts_with("size_of") => {}
        _ => bad(dg, e.span),
    }
}
