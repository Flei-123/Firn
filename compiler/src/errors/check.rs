// SPDX-License-Identifier: MPL-2.0
//! Type check of error constructors, `try`, `catch`, `==` between error
//! values and the implicit conversion into a union.

use super::{
    catch_bind, error_set_of, has_data, is_error_set_name, set_by_name, set_type, union_of,
    variant_code, CatchInfo, CoerceInfo, CoerceKind, TryInfo, UnionInfo, Wrap, CATCH_NAME, REG,
    TRY_NAME,
};
use crate::ast::{BinOp, Expr, ExprId, ExprKind};
use crate::diag::Span;
use crate::sema::Checker;
use crate::sema_match::enum_by_name;
use crate::types::Type;

/// Assignment compatibility as in `sema.rs` (private there): equal types,
/// for pointers without regard to the `mut` marking.
///
/// **ROUND 68** — the free upcast belongs in here as well. Without it
/// `return derived` in a function of return type `AllocError!Gc[Base]` was
/// rejected although `let up: Gc[Base] = derived` right beside it was
/// allowed: the ordinary path (`sema::assignable`) knew the rule of
/// SPEC §4.4, this copy did not (docs/ROUND63.md, gap 7 — about 200 places
/// in `lib/js/` had to insert a local of the base type in between).
/// `lib/firnc1/types.fi::compatible` has had the rule since round 54; the
/// two compilers agree again only now.
fn compatible(a: &Type, b: &Type) -> bool {
    if a.is_error() || b.is_error() {
        return true;
    }
    // HOOK gc: `Gc[Derived]` -> `Gc[Base]`, and ONLY in that direction.
    if crate::gc::is_upward(a, b) {
        return true;
    }
    match (a, b) {
        (Type::Ptr { inner: x, .. }, Type::Ptr { inner: y, .. }) => compatible(x, y),
        _ => a == b,
    }
}

/// `// HOOK fehlerunionen` in `sema::call`: `try`, `catch` and
/// `ErrorSet::Variant`. Yields `None` when it is none of those.
pub(crate) fn hook_call(
    ck: &mut Checker,
    id: ExprId,
    name: &str,
    args: &[Expr],
    nspan: Span,
    espan: Span,
) -> Option<Type> {
    if name == TRY_NAME {
        return Some(check_try(ck, id, args, espan));
    }
    if name == CATCH_NAME {
        return Some(check_catch(ck, id, args));
    }
    let (sname, vname) = name.split_once("::")?;
    if !is_error_set_name(sname) {
        return None;
    }
    if variant_code(sname, vname).is_none() {
        return Some(unknown_variant(ck, sname, vname, args, nspan));
    }
    // A set with data is an enum: the payload is checked like any other one.
    if has_data(sname) {
        return None;
    }
    for a in args {
        ck.type_out_expr(a);
    }
    if !args.is_empty() {
        ck.dg.error(
            espan,
            format!("the error variant '{}::{}' carries no payload", sname, vname),
        );
    }
    Some(set_type(sname).unwrap_or(Type::Error))
}

fn unknown_variant(
    ck: &mut Checker,
    set: &str,
    variant: &str,
    args: &[Expr],
    nspan: Span,
) -> Type {
    for a in args {
        ck.type_out_expr(a);
    }
    let known = set_by_name(set).map(|s| s.variants.join(", ")).unwrap_or_default();
    ck.dg.error_note(
        nspan,
        format!("error set '{}' has no variant '{}'", set, variant),
        format!("known are: {}", known),
    );
    Type::Error
}

// ------------------------------------------------------------------------ try

fn check_try(ck: &mut Checker, id: ExprId, args: &[Expr], espan: Span) -> Type {
    let Some(arg) = args.first() else { return Type::Error };
    let got = ck.expr(arg, None);
    let Some(inner) = union_of(&got) else {
        if !got.is_error() {
            ck.dg.error_note(
                arg.span,
                format!(
                    "'try' expects a value of an error union, found {}",
                    ck.tcx.name_of(&got)
                ),
                "an error union is made from a return type of the form 'E!T'",
            );
        }
        return Type::Error;
    };
    let val = inner.val_ty.clone();
    let ret = ck.ret.clone();
    let Some(outer) = union_of(&ret) else {
        ck.dg.error_note(
            espan,
            format!(
                "'try' is only allowed in a function with an error union return type, this one returns {}",
                ck.tcx.name_of(&ret)
            ),
            "write the return type as 'E!T' or use 'catch'",
        );
        return val;
    };
    let wrap = match wrap_for(&inner, &outer) {
        Ok(wrap) => wrap,
        Err(note) => {
            ck.dg.error_note(
                espan,
                format!(
                    "'try' yields errors of the set '{}', the function yields errors of the set '{}'",
                    inner.set, outer.set
                ),
                note,
            );
            return val;
        }
    };
    REG.with(|r| r.borrow_mut().tries.insert(id, TryInfo { inner, wrap }));
    val
}

/// How the error of `inner` enters the set of `outer`: unchanged for equal
/// sets, else as the payload of the ONE variant that carries it.
fn wrap_for(inner: &UnionInfo, outer: &UnionInfo) -> Result<Option<Wrap>, String> {
    if inner.set == outer.set {
        return Ok(None);
    }
    let carriers: Vec<_> = enum_by_name(&outer.set)
        .filter(|_| has_data(&outer.set))
        .map(|d| d.variants)
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.fields.len() == 1 && error_set_of(&v.fields[0]).as_ref() == Some(&inner.set))
        .collect();
    match carriers.as_slice() {
        [v] => Ok(Some(Wrap { tag: v.tag, offset: v.offsets[0] })),
        [] => Err(format!(
            "add a variant to '{}' that carries the cause, e.g. 'Cause({})'",
            outer.set, inner.set
        )),
        _ => Err(format!(
            "several variants of '{}' carry '{}': write 'catch |e| return {}::..(e)'",
            outer.set, inner.set, outer.set
        )),
    }
}

// ---------------------------------------------------------------------- catch

fn check_catch(ck: &mut Checker, id: ExprId, args: &[Expr]) -> Type {
    let (Some(lhs), Some(rhs)) = (args.first(), args.get(1)) else {
        return Type::Error;
    };
    let got = ck.expr(lhs, None);
    let Some(inner) = union_of(&got) else {
        if !got.is_error() {
            ck.dg.error_note(
                lhs.span,
                format!(
                    "'catch' expects a value of an error union on the left, found {}",
                    ck.tcx.name_of(&got)
                ),
                "an error union is made from a return type of the form 'E!T'",
            );
        }
        ck.type_out_expr(rhs);
        return Type::Error;
    };
    let want = inner.val_ty.clone();
    // `catch |e| …`: the error value is visible in the handler.
    let bind = catch_bind(id);
    if let Some(name) = &bind {
        let set_ty = set_type(&inner.set).unwrap_or(Type::Error);
        ck.scopes.push(crate::fx::HashMap::default());
        ck.declare_var(name, set_ty, false, rhs.span);
    }
    let rt = ck.expr(rhs, Some(&want));
    if bind.is_some() {
        ck.scopes.pop();
    }
    let leaves = crate::sema_matchexpr::diverges(rhs) || crate::sema_match::match_returns(rhs);
    if !leaves && !rt.is_error() && !want.is_error() && !compatible(&rt, &want) {
        ck.dg.error_note(
            rhs.span,
            format!(
                "the replacement value of 'catch' has type {}, expected {}",
                ck.tcx.name_of(&rt),
                ck.tcx.name_of(&want)
            ),
            "there is no implicit conversion",
        );
    }
    REG.with(|r| r.borrow_mut().catches.insert(id, CatchInfo { inner }));
    want
}

// ------------------------------------------------------------------------- ==

/// `// HOOK fehlerunionen` in `sema::binary`: `e == E::NotFound` compares
/// two error values of the same set. Yields `None` when it is no such
/// comparison — the ordinary check runs then.
pub(crate) fn hook_binary(
    ck: &mut Checker,
    op: BinOp,
    l: &Expr,
    r: &Expr,
    espan: Span,
) -> Option<Type> {
    if !matches!(op, BinOp::Eq | BinOp::Ne) {
        return None;
    }
    if quiet_set(ck, l).is_none() && quiet_set(ck, r).is_none() {
        return None;
    }
    let lt = ck.expr(l, None);
    let rt = ck.expr(r, None);
    match (error_set_of(&lt), error_set_of(&rt)) {
        (Some(a), Some(b)) if a == b => {
            if has_data(&a) && !is_plain_variant(l) && !is_plain_variant(r) {
                ck.dg.error_note(
                    espan,
                    format!("two values of the error set '{}' cannot be compared, it carries data", a),
                    "compare with a variant without data, or use 'match'",
                );
            }
        }
        _ => {
            if !lt.is_error() && !rt.is_error() {
                ck.dg.error_note(
                    espan,
                    format!(
                        "comparison expects two error values of the same set, found {} and {}",
                        ck.tcx.name_of(&lt),
                        ck.tcx.name_of(&rt)
                    ),
                    "there is no implicit conversion",
                );
            }
        }
    }
    Some(Type::Bool)
}

/// `E::V` where `V` carries no data: the tag alone decides the comparison.
fn is_plain_variant(e: &Expr) -> bool {
    let ExprKind::Call(name, args, _) = &e.kind else { return false };
    let Some((set, variant)) = name.split_once("::") else { return false };
    args.is_empty()
        && enum_by_name(set)
            .and_then(|d| d.variant(variant).map(|v| v.field_tys.is_empty()))
            .unwrap_or(false)
}

/// Type of an expression as far as it is recognizable WITHOUT a check: an
/// error variant or a variable that already carries an error set type.
fn quiet_set(ck: &Checker, e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Call(name, _, _) => {
            let (set, _) = name.split_once("::")?;
            is_error_set_name(set).then(|| set.to_string())
        }
        ExprKind::Ident(n) => error_set_of(&ck.lookup_var(n)?.ty),
        _ => None,
    }
}

// ------------------------------------------------------------------- Coercion

/// `// HOOK fehlerunionen` in `sema::check_stmt` (`return`, `let`,
/// assignment): implicit conversion into an error union. Yields `false` when
/// `want` is no error union — the ordinary check runs then.
pub(crate) fn hook_coerce(ck: &mut Checker, e: &Expr, want: &Type) -> bool {
    let Some(u) = union_of(want) else { return false };
    let got = ck.expr(e, Some(&u.val_ty));
    if got.is_error() || got == *want {
        return true; // reported already, or nothing to convert
    }
    let kind = match error_set_of(&got) {
        Some(set) if set == u.set => CoerceKind::FromError,
        Some(set) => {
            ck.dg.error(
                e.span,
                format!(
                    "error value of the set '{}' does not fit the error set '{}'",
                    set, u.set
                ),
            );
            return true;
        }
        None if compatible(&got, &u.val_ty) => CoerceKind::FromValue,
        None => {
            ck.dg.error_note(
                e.span,
                format!(
                    "expected {} (success value {} or an error of the set '{}'), found {}",
                    ck.tcx.name_of(want),
                    ck.tcx.name_of(&u.val_ty),
                    u.set,
                    ck.tcx.name_of(&got)
                ),
                "there is no implicit conversion",
            );
            return true;
        }
    };
    REG.with(|r| {
        r.borrow_mut()
            .coerce
            .insert(e.id, CoerceInfo { kind, union: u })
    });
    true
}
