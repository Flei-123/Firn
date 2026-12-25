// SPDX-License-Identifier: MPL-2.0
//! Methods with their own type parameters (r1746): `fn map[U](*self, f: fn(T) -> U) -> Vec[U]`.
//!
//! An ordinary method of a generic type is expanded with the struct instance. That is
//! impossible here, because `U` is only known at the call. The template is stored under
//! `Vec__map` with the parameters `[T, U]`; `call` solves them for one call `x.map(f)`,
//! records the instance and renames the call to `x.map__f64(f)`. The instance is the plain
//! function `Vec__i32__map__f64`, so everything behind this pass (receiver adaptation,
//! moves, lowering) sees an ordinary method.
//!
//! Evidence for the open parameters, strongest first: receiver, typed arguments, the
//! expected result type, the body of a lambda argument, literal defaults. When the body of
//! a lambda is not evident from the syntax, the type checker is asked once (`Probe`).

use crate::ast::*;
use crate::diag::Span;
use crate::fx::HashMap;
use crate::lambda::{self, Cx};
use crate::parser::Parser;
use crate::sema_generic::{self as generic, FnTemplate, Instantiation, TyParam};
use crate::types::{Type, TypeCtx};

type Bindings = HashMap<String, TypeExpr>;

/// What the type checker found out about code the syntax alone does not explain.
#[derive(Default)]
pub(crate) struct Probe {
    /// receiver expression -> function its method call reaches (`Vec__i32__map`)
    pub(crate) targets: HashMap<ExprId, String>,
    /// lambda id -> type of its result expression
    pub(crate) results: HashMap<u32, TypeExpr>,
    /// source expression of a `for` -> its type (forloop/)
    pub(crate) sources: HashMap<ExprId, crate::forloop::Source>,
}

pub(crate) fn register(p: &mut Parser, base: &str, mut params: Vec<TyParam>, own: Vec<TyParam>, decl: FnDecl) {
    let method = decl.name[base.len() + crate::impls::SEP.len()..].to_string();
    let span = decl.span;
    // Two modules may both declare a struct `Pt` (renamed later, the template key is not);
    // the names of generic types hold program wide.
    let key = if params.is_empty() { format!("{}@{}", decl.name, span.file) } else { decl.name.clone() };
    if let Some(dup) = own.iter().find(|o| params.iter().any(|p| p.name == o.name)) {
        p.dg.error(span, format!("type parameter '{}' is already declared", dup.name));
        return;
    }
    params.extend(own);
    if !generic::add_generic_method(&method, key, FnTemplate { params, decl }) {
        p.dg.error(span, format!("method '{}' of '{}' is already declared", method, base));
    }
}

/// The template behind `recv.method(..)` and the parameters the receiver type settles.
fn template_for(method: &str, recv: &TypeExpr) -> Option<(String, FnTemplate, Bindings)> {
    generic::generic_method_keys(method).into_iter().find_map(|key| {
        let tpl = generic::fn_template(&key)?;
        let self_ty = lambda::strip(tpl.decl.params.first()?.ty.clone());
        let mut map = Bindings::default();
        generic::unify_ty(&self_ty, recv, &tpl.params, &mut map).then_some((key, tpl, map))
    })
}

fn receiver_type(cx: &Cx, method: &str, recv: &Expr) -> Option<TypeExpr> {
    if let Some(t) = lambda::expr_ty(cx, recv) {
        return Some(lambda::strip(t));
    }
    let full = cx.probe?.targets.get(&recv.id)?;
    let owner = full.strip_suffix(&format!("{}{}", crate::impls::SEP, method))?;
    Some(TypeExpr::Named(owner.to_string(), recv.span))
}

/// Is this `x.m(..)` with a name that some type declares as a generic method?
pub(crate) fn is_call(name: &str) -> bool {
    crate::impls::method_name(name).is_some_and(|m| !generic::generic_method_keys(m).is_empty())
}

/// Fills the defaults and orders the named arguments of `x.m(..)` once the type of `x`
/// says which generic method it is.
pub(crate) fn bind_defaults(cx: &mut Cx, name: &str, args: &mut Vec<Expr>, at: Span) {
    let Some(method) = crate::impls::method_name(name) else { return };
    let Some(recv) = args.first().and_then(|a| receiver_type(cx, method, a)) else { return };
    let TypeExpr::Named(owner, _) = &recv else { return };
    if cx.sigs.contains_key(&crate::impls::fn_name(owner, method)) {
        return;
    }
    let Some((_, tpl, _)) = template_for(method, &recv) else { return };
    crate::dargs::bind_method(&tpl.decl, method.to_string(), args, &mut cx.next, cx.dg, at);
}

/// Solves a call of a generic method. `Some(parameter types)` = the call was renamed to an
/// instance; `None` = no generic method, or not solvable yet (`Cx::unsolved` is set then).
pub(crate) fn call(cx: &mut Cx, name: &mut String, args: &mut [Expr], want: Option<&TypeExpr>, at: Span) -> Option<Vec<TypeExpr>> {
    let method = crate::impls::method_name(name)?.to_string();
    if generic::generic_method_keys(&method).is_empty() {
        return None;
    }
    let Some(recv) = receiver_type(cx, &method, args.first()?) else {
        cx.unsolved = true;
        return None;
    };
    let TypeExpr::Named(owner, _) = &recv else { return None };
    if cx.sigs.contains_key(&crate::impls::fn_name(owner, &method)) {
        return None;
    }
    let (key, tpl, map) = template_for(&method, &recv)?;
    if tpl.decl.params.len() != args.len() {
        cx.dg.error(
            at,
            format!("method '{}.{}' expects {} argument(s), found {}", owner, method, tpl.decl.params.len() - 1, args.len() - 1),
        );
        return None;
    }
    let settled = map.len();
    let map = solve(cx, &tpl, map, args, want, 1)?;
    let targs = generic::collect_args(&tpl.params, &map)?;
    let own = generic::mangle(&method, &targs[settled..]);
    let instance = crate::impls::fn_name(owner, &own);
    Some(use_instance(cx, name, crate::impls::P_CALL, &own, instance, key, &tpl, targs, &map, at))
}

/// `apply(4, |x| x as f64)`: a bare generic call whose open parameters only a lambda settles.
pub(crate) fn bare_call(cx: &mut Cx, name: &mut String, args: &mut [Expr], want: Option<&TypeExpr>, at: Span) -> Option<Vec<TypeExpr>> {
    if !args.iter().any(|a| matches!(a.kind, ExprKind::Lambda(_))) {
        return None;
    }
    let tpl = generic::fn_template(name)?;
    if tpl.decl.params.len() != args.len() {
        return None;
    }
    let map = solve(cx, &tpl, Bindings::default(), args, want, 0)?;
    let targs = generic::collect_args(&tpl.params, &map)?;
    let instance = generic::mangle(name, &targs);
    let key = name.clone();
    Some(use_instance(cx, name, "", &instance.clone(), instance, key, &tpl, targs, &map, at))
}

#[allow(clippy::too_many_arguments)]
fn use_instance(
    cx: &mut Cx,
    name: &mut String,
    prefix: &str,
    written: &str,
    instance: String,
    base: String,
    tpl: &FnTemplate,
    args: Vec<TypeExpr>,
    map: &Bindings,
    span: Span,
) -> Vec<TypeExpr> {
    generic::record_inst(&instance, Instantiation { base, args, span, is_abstract: false, is_fn: true });
    if let Some(r) = &tpl.decl.ret {
        cx.inst_rets.insert(instance, crate::mono::subst_for_infer(r, map));
    }
    *name = format!("{}{}", prefix, written);
    cx.pending = true;
    tpl.decl.params.iter().map(|p| crate::mono::subst_for_infer(&p.ty, map)).collect()
}

/// Binds every type parameter of `tpl`, or `None` (with `Cx::unsolved` set when another
/// round with the answers of the type checker can help).
fn solve(cx: &mut Cx, tpl: &FnTemplate, mut map: Bindings, args: &mut [Expr], want: Option<&TypeExpr>, skip: usize) -> Option<Bindings> {
    let done = |m: &Bindings| tpl.params.iter().all(|p| m.contains_key(&p.name));
    let decls: Vec<(&TypeExpr, &Expr)> = tpl.decl.params.iter().map(|p| &p.ty).zip(args.iter()).skip(skip).collect();
    let mut weak: Vec<(&TypeExpr, TypeExpr)> = Vec::new();
    for (d, a) in &decls {
        if matches!(a.kind, ExprKind::Lambda(_)) {
            continue;
        }
        let (strong, literal) = lambda::arg_ty(cx, a);
        if let Some(t) = strong {
            generic::unify_into(&tpl.params, d, &t, &mut map);
        } else if let Some(t) = literal {
            weak.push((d, t));
        }
    }
    if let (Some(w), Some(r)) = (want, &tpl.decl.ret) {
        generic::unify_into(&tpl.params, r, w, &mut map);
    }
    for pass in [Evidence::Strong, Evidence::Literal] {
        for (d, a) in &decls {
            if let (ExprKind::Lambda(l), false) = (&a.kind, done(&map)) {
                from_lambda(cx, tpl, d, l, pass, &mut map);
            }
        }
        for (d, t) in weak.drain(..) {
            generic::unify_into(&tpl.params, d, &t, &mut map);
        }
    }
    if cx.last_round && !done(&map) {
        assume_parameter_type(tpl, &decls, &mut map);
    }
    if done(&map) {
        return Some(map);
    }
    // the type checker can only answer for a lambda whose parameters have types
    for (p, a) in tpl.decl.params.iter().zip(args.iter_mut()).skip(skip) {
        if let (TypeExpr::Fn { params, .. }, ExprKind::Lambda(l)) = (&p.ty, &mut a.kind) {
            for (d, lp) in params.iter().zip(l.params.iter_mut()) {
                if let (true, Some(t)) = (lambda::is_infer(&lp.ty), settled_type(tpl, d, &map)) {
                    lp.ty = t;
                }
            }
        }
    }
    cx.unsolved = true;
    None
}

/// Nothing explains the result of the lambda: assume `fn(T) -> T`, so that the type checker
/// reports the real error inside the body instead of "cannot infer".
fn assume_parameter_type(tpl: &FnTemplate, decls: &[(&TypeExpr, &Expr)], map: &mut Bindings) {
    for (d, a) in decls {
        if let (TypeExpr::Fn { params, ret: Some(ret), .. }, ExprKind::Lambda(_)) = (d, &a.kind) {
            if let Some(t) = params.iter().find_map(|p| settled_type(tpl, p, map)) {
                generic::unify_into(&tpl.params, ret, &t, map);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Evidence {
    Strong,
    Literal,
}

/// Unifies the declared `fn(..) -> R` with what the lambda says about itself.
fn from_lambda(cx: &mut Cx, tpl: &FnTemplate, decl: &TypeExpr, l: &LambdaDecl, pass: Evidence, map: &mut Bindings) {
    let TypeExpr::Fn { params, ret, .. } = decl else { return };
    if params.len() != l.params.len() {
        return;
    }
    for (d, p) in params.iter().zip(&l.params) {
        if !lambda::is_infer(&p.ty) {
            generic::unify_into(&tpl.params, d, &p.ty, map);
        }
    }
    let Some(ret) = ret else { return };
    let known: Vec<Option<TypeExpr>> = params.iter().map(|d| settled_type(tpl, d, map)).collect();
    let (strong, literal) = lambda::lambda_result(cx, l, &known);
    let probed = || cx.probe.and_then(|p| p.results.get(&l.id).cloned());
    let found = match pass {
        Evidence::Strong => strong.or_else(probed),
        Evidence::Literal => literal.map(|t| widen_literal(t, &known)),
    };
    if let Some(t) = found {
        generic::unify_into(&tpl.params, ret, &t, map);
    }
}

/// `d` with the bindings applied, `None` while it still mentions an open parameter.
fn settled_type(tpl: &FnTemplate, d: &TypeExpr, map: &Bindings) -> Option<TypeExpr> {
    let open = tpl.params.iter().any(|p| !map.contains_key(&p.name) && mentions(d, &p.name));
    (!open).then(|| crate::mono::subst_for_infer(d, map))
}

/// Does `t` use the type parameter `param`, also inside `Vec[param]` or as `param::Item`?
pub(crate) fn mentions(t: &TypeExpr, param: &str) -> bool {
    match t {
        TypeExpr::Named(n, _) => {
            n == param
                || n.strip_prefix(param).is_some_and(|rest| rest.starts_with(crate::assoc::PATH_SEP))
                || generic::instantiation(n).is_some_and(|i| i.args.iter().any(|a| mentions(a, param)))
        }
        TypeExpr::Ptr { inner, .. } => mentions(inner, param),
        TypeExpr::Array { elem, .. } => mentions(elem, param),
        TypeExpr::Fn { params, ret, .. } => {
            params.iter().any(|p| mentions(p, param)) || ret.as_ref().is_some_and(|r| mentions(r, param))
        }
        TypeExpr::Tuple(es, _) => es.iter().any(|e| mentions(e, param)),
    }
}

/// `v.map(|x| 0)` on a `Vec[i64]` stays a `Vec[i64]`: a literal takes the type of the first
/// parameter it fits, only then its default (`i32`, `f64`).
fn widen_literal(literal: TypeExpr, params: &[Option<TypeExpr>]) -> TypeExpr {
    let class = |t: &TypeExpr| match t {
        TypeExpr::Named(n, _) => match crate::types::canon_name(n) {
            "f32" | "f64" => Some('f'),
            "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" => Some('i'),
            _ => None,
        },
        _ => None,
    };
    let fits = params.iter().flatten().find(|p| class(p).is_some() && class(p) == class(&literal));
    fits.cloned().unwrap_or(literal)
}

/// The source form of a checked type; `None` for types without one (literals, errors).
pub(crate) fn type_expr_of(tcx: &TypeCtx, t: &Type, at: Span) -> Option<TypeExpr> {
    Some(match t {
        Type::Ptr { mutable, reference, inner } if tcx.gc_class_name(inner).is_none() => {
            TypeExpr::Ptr { mutable: *mutable, reference: *reference, inner: Box::new(type_expr_of(tcx, inner, at)?), span: at }
        }
        Type::Ptr { inner, .. } => {
            TypeExpr::Named(format!("{}{}", crate::gc::P_TY_PUB, tcx.gc_class_name(inner)?), at)
        }
        Type::Array(elem, len) => TypeExpr::Array { elem: Box::new(type_expr_of(tcx, elem, at)?), len: *len, span: at },
        Type::Fn { params, ret } => TypeExpr::Fn {
            params: params.iter().map(|p| type_expr_of(tcx, p, at)).collect::<Option<_>>()?,
            ret: match **ret {
                Type::Void => None,
                _ => Some(Box::new(type_expr_of(tcx, ret, at)?)),
            },
            span: at,
        },
        Type::Void | Type::Error | Type::UntypedInt => return None,
        other => TypeExpr::Named(tcx.name_of(other), at),
    })
}
