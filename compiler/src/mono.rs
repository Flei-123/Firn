// SPDX-License-Identifier: MPL-2.0
//! Monomorphization of generic templates (`L5`, module `types`).
//!
//! Runs between parser and type checker: for every type combination used by
//! the source text a concrete function or a concrete struct comes about,
//! named per the contract `name__T1_T2` (see `sema_generic.rs`).
//! After that the type checker sees plain, fully concrete code only.
//!
//! Errors of this stage (wrong number of type arguments, unmet bound,
//! generic name without type arguments) are reported with line and
//! column; there is no crash.

use crate::fx::{HashMap, HashSet};

use crate::ast::{Block, BodyAt, Expr, ExprKind, FnDecl, Program, Stmt, StructDecl, TypeExpr};
use crate::diag::{Diags, Span};
use crate::recheck;
use crate::sema_generic::{
    self, instantiation, is_generic_fn, is_generic_struct, mangle, Bound, Instantiation,
};

thread_local! {
    static FRESH_LAMBDA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Upper bound against endless instantiation chains (`Vec[Vec[Vec[..]]]`).
const MAX_INSTANCES: usize = 4096;

pub fn expand(prog: &mut Program, dg: &mut Diags) {
    // All function names BEFORE instantiation — the bound check reads from
    // that which method of a type is missing (`T__m`). During instantiation
    // only monomorphized functions join; no interface is ever implemented
    // for those (`impl I for Vec__i32` cannot be written), so the snapshot
    // taken now suffices.
    let fnames: HashSet<String> = prog.funcs.iter().map(|f| f.name.clone()).collect();
    let mut queue: Vec<(String, Instantiation)> = sema_generic::instantiations()
        .into_iter()
        .filter(|(_, i)| !i.is_abstract)
        .collect();
    queue.extend(recheck::wanted_instances());
    queue.reverse();
    let written = prog.funcs.len();
    let mut done: HashSet<String> = HashSet::default();
    let mut next_id = prog.expr_count;
    let mut count = 0usize;

    while let Some((mangled, inst)) = queue.pop() {
        if !done.insert(mangled.clone()) {
            continue;
        }
        // an instance found inside another one must be known to later inference, too
        sema_generic::record_inst(&mangled, inst.clone());
        count += 1;
        if count > MAX_INSTANCES {
            dg.error(
                inst.span,
                "monomorphization: too many instantiations (recursive generic use?)",
            );
            break;
        }
        if inst.is_fn {
            expand_fn(prog, dg, &fnames, &mangled, &inst, &mut queue, &mut next_id);
        } else {
            expand_struct(prog, dg, &fnames, &mangled, &inst, &mut queue, &mut next_id);
        }
    }
    prog.expr_count = next_id;
    recheck::sort_functions(&mut prog.funcs[written..]);

    // Generic names without type arguments are an error with line/column.
    // Bare calls and struct literals are reported later (`check_bare_values`):
    // lambda.rs may still infer their type arguments.
    check_bare_uses(prog, dg, false);
}

/// Bare calls (r742b) and struct literals that lambda.rs could not complete.
pub fn check_bare_values(prog: &Program, dg: &mut Diags) {
    check_bare_uses(prog, dg, true);
}

/// r742: instances recorded AFTER `expand` (lambda.rs infers the type arguments
/// of `apply(id, 4)` from the expected `fn` type). Expands only what is missing.
pub fn expand_late(prog: &mut Program, dg: &mut Diags) {
    let fnames: HashSet<String> = prog.funcs.iter().map(|f| f.name.clone()).collect();
    let mut done: HashSet<String> = fnames.clone();
    done.extend(prog.structs.iter().map(|s| s.name.clone()));
    let mut queue: Vec<(String, Instantiation)> = sema_generic::instantiations()
        .into_iter()
        .filter(|(m, i)| !i.is_abstract && !done.contains(m) && crate::sema_match::enum_by_name(m).is_none())
        .collect();
    queue.reverse();
    let mut next_id = prog.expr_count;
    while let Some((mangled, inst)) = queue.pop() {
        if !done.insert(mangled.clone()) {
            continue;
        }
        if !inst.is_fn && crate::sema_match::enum_by_name(&mangled).is_some() {
            continue;
        }
        sema_generic::record_inst(&mangled, inst.clone());
        if inst.is_fn {
            expand_fn(prog, dg, &fnames, &mangled, &inst, &mut queue, &mut next_id);
        } else {
            expand_struct(prog, dg, &fnames, &mangled, &inst, &mut queue, &mut next_id);
        }
    }
    prog.expr_count = next_id;
}

// ------------------------------------------------------------ Instantiations

const IMPL_SITE: &str = "generic impl";

fn bind_params(
    dg: &mut Diags,
    fnames: &HashSet<String>,
    params: &[sema_generic::TyParam],
    inst: &Instantiation,
    what: &str,
) -> Option<HashMap<String, TypeExpr>> {
    if params.len() != inst.args.len() {
        dg.error(
            inst.span,
            format!(
                "{} '{}' expects {} type argument(s), found {}",
                what,
                inst.base,
                params.len(),
                inst.args.len()
            ),
        );
        return None;
    }
    let mut map = HashMap::default();
    for (p, a) in params.iter().zip(inst.args.iter()) {
        // EVERY bound must hold. What is reported is the FIRST violated one —
        // a cascade of follow-up messages about the same type argument says
        // nothing new.
        // an `impl` header only repeats the names: the type declares what they are
        if what != IMPL_SITE && !crate::const_param::check_kind(dg, p, a, &inst.base, inst.span) {
            return None;
        }
        for b in &p.bounds {
            if !bound_ok(dg, fnames, a, b, &p.name, inst) {
                return None;
            }
        }
        map.insert(p.name.clone(), a.clone());
    }
    Some(map)
}

/// A single bound against one type argument. `true` = satisfied.
///
/// The three builtin bounds are decided by `satisfies` from the type shape
/// alone. An INTERFACE BOUND goes to `iface.rs`: only there is it written
/// which implementations exist and which method is missing.
fn bound_ok(
    dg: &mut Diags,
    fnames: &HashSet<String>,
    arg: &TypeExpr,
    b: &Bound,
    pname: &str,
    inst: &Instantiation,
) -> bool {
    if let Bound::Iface(i) = b {
        return crate::iface::bound_check(
            dg, fnames, arg, i, pname, &inst.base, inst.span,
        );
    }
    if satisfies(arg, b) {
        return true;
    }
    dg.error_note(
        inst.span,
        format!(
            "type argument '{}' does not satisfy the bound '{}' of the type parameter '{}' of '{}'",
            sema_generic::type_tag(arg),
            b.name(),
            pname,
            inst.base
        ),
        match b {
            Bound::Int => "allowed are i8..i64, u8..u64, usize, isize",
            Bound::Scalar => "allowed are integers, floats, bool and pointers",
            Bound::Plain => "allowed are integers, floats, bool, pointers and str",
            _ => "no type satisfies this bound",
        },
    );
    false
}

fn expand_fn(
    prog: &mut Program,
    dg: &mut Diags,
    fnames: &HashSet<String>,
    mangled: &str,
    inst: &Instantiation,
    queue: &mut Vec<(String, Instantiation)>,
    next_id: &mut u32,
) {
    let tpl = match sema_generic::fn_template(&inst.base) {
        Some(t) => t,
        None => {
            dg.error(
                inst.span,
                format!("unknown generic function '{}'", inst.base),
            );
            return;
        }
    };
    let map = match bind_params(dg, fnames, &tpl.params, inst, "generic function") {
        Some(m) => m,
        None => return,
    };
    let decl = instantiate_fn(&tpl.decl, mangled, &map, queue, next_id);
    recheck::note_instance(mangled, mangled, inst);
    prog.funcs.push(decl);
}

fn instantiate_fn(
    template: &FnDecl,
    name: &str,
    map: &HashMap<String, TypeExpr>,
    queue: &mut Vec<(String, Instantiation)>,
    next_id: &mut u32,
) -> FnDecl {
    crate::lazy_methods::note(name);
    substitute_fn(template, name, map, queue, next_id)
}

/// The template to make the instance `name` of. In a partial check (`recheck/`) an instance
/// that passed the last full run has no body; for every other one the template needs its own.
fn template_of(name: &str, template: &FnDecl) -> FnDecl {
    let mut template = template.clone();
    if recheck::passed(name) {
        let at = template.body.span;
        template.body = Block { stmts: Vec::new(), span: at, end: at };
        template.body_at = BodyAt::Passed;
    } else if template.passed() {
        recheck::want_template(template.span);
    }
    template
}

/// The template under `name` with `map` applied to signature and body.
pub(crate) fn substitute_fn(
    template: &FnDecl,
    name: &str,
    map: &HashMap<String, TypeExpr>,
    queue: &mut Vec<(String, Instantiation)>,
    next_id: &mut u32,
) -> FnDecl {
    let mut decl = template_of(name, template);
    decl.name = name.to_string();
    for p in decl.params.iter_mut() {
        p.ty = subst_ty(&p.ty, map, queue);
        if let Some(d) = p.default.as_mut() {
            subst_expr(d, map, queue);
            renumber_expr(d, next_id);
        }
    }
    if let Some(r) = decl.ret.as_mut() {
        *r = subst_ty(r, map, queue);
    }
    subst_block(&mut decl.body, map, queue);
    FRESH_LAMBDA.with(|f| f.set(true));
    renumber_block(&mut decl.body, next_id);
    FRESH_LAMBDA.with(|f| f.set(false));
    decl
}

fn expand_methods(
    prog: &mut Program,
    dg: &mut Diags,
    fnames: &HashSet<String>,
    mangled: &str,
    inst: &Instantiation,
    queue: &mut Vec<(String, Instantiation)>,
    next_id: &mut u32,
) {
    for (method, tpl) in sema_generic::method_templates(&inst.base) {
        let mut probe = Diags::new("", "");
        let map = match bind_params(&mut probe, fnames, &tpl.params, inst, IMPL_SITE) {
            Some(m) => m,
            None => continue,
        };
        let name = format!("{}__{}", mangled, method);
        let decl = if crate::iface_instances::is_interface_method(&inst.base, &method) {
            substitute_fn(&tpl.decl, &name, &map, queue, next_id)
        } else {
            instantiate_fn(&tpl.decl, &name, &map, queue, next_id)
        };
        recheck::note_instance(&name, mangled, inst);
        prog.funcs.push(decl);
    }
}

fn expand_struct(
    prog: &mut Program,
    dg: &mut Diags,
    fnames: &HashSet<String>,
    mangled: &str,
    inst: &Instantiation,
    queue: &mut Vec<(String, Instantiation)>,
    next_id: &mut u32,
) {
    if let Some(tpl) = crate::generic_enum::template(&inst.base) {
        expand_enum(dg, fnames, mangled, inst, &tpl, queue);
        expand_methods(prog, dg, fnames, mangled, inst, queue, next_id);
        return;
    }
    let tpl = match sema_generic::struct_template(&inst.base) {
        Some(t) => t,
        None => {
            dg.error(
                inst.span,
                format!("unknown generic struct '{}'", inst.base),
            );
            return;
        }
    };
    let map = match bind_params(dg, fnames, &tpl.params, inst, "generic struct") {
        Some(m) => m,
        None => return,
    };
    let mut decl: StructDecl = tpl.decl.clone();
    decl.name = mangled.to_string();
    for (_, te, _) in decl.fields.iter_mut() {
        *te = subst_ty(te, &map, queue);
    }
    prog.structs.push(decl);
    expand_methods(prog, dg, fnames, mangled, inst, queue, next_id);
}

fn expand_enum(
    dg: &mut Diags,
    fnames: &HashSet<String>,
    mangled: &str,
    inst: &Instantiation,
    tpl: &crate::generic_enum::EnumTemplate,
    queue: &mut Vec<(String, Instantiation)>,
) {
    let map = match bind_params(dg, fnames, &tpl.params, inst, "generic enum") {
        Some(m) => m,
        None => return,
    };
    let mut def = tpl.def.clone();
    def.name = mangled.to_string();
    def.base = Some(inst.base.clone());
    for v in def.variants.iter_mut() {
        for te in v.field_tys.iter_mut() {
            *te = subst_ty(te, &map, queue);
        }
    }
    if !crate::sema_match::register_enum(def) {
        dg.error(inst.span, format!("enum '{}' is already declared", mangled));
    }
}

/// Does the type argument `a` satisfy the bound `b`? (No message; `bound_ok` reports.)
pub(crate) fn bound_holds(a: &TypeExpr, b: &Bound) -> bool {
    match (b, a) {
        (Bound::Iface(i), TypeExpr::Named(n, _)) => crate::iface::implements(i, crate::types::canon_name(n)),
        _ => satisfies(a, b),
    }
}

fn satisfies(te: &TypeExpr, b: &Bound) -> bool {
    match b {
        Bound::Any => true,
        Bound::Int => matches!(te, TypeExpr::Named(n, _) if is_int_name(n)),
        Bound::Plain => matches!(te, TypeExpr::Named(n, _) if crate::types::canon_name(n) == "str") || satisfies(te, &Bound::Scalar),
        Bound::Scalar => match te {
            TypeExpr::Ptr { .. } => true,
            TypeExpr::Named(n, _) => is_int_name(n) || matches!(crate::types::canon_name(n), "bool" | "char" | "f32" | "f64"),
            TypeExpr::Array { .. } => false,
            // Round 58: a function value is one word wide, so it is a scalar.
            TypeExpr::Fn { .. } => true,
            // Round TUPLES: a tuple is a struct, not a scalar.
            TypeExpr::Tuple(..) => false,
        },
        // Interfaces are decided by `iface.rs`, not by the type shape.
        Bound::Iface(_) => false,
    }
}

fn is_int_name(n: &str) -> bool {
    matches!(
        crate::types::canon_name(n),
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize"
    )
}

// ------------------------------------------------------------- Substitution

/// r742b: a template type with the type parameters replaced (inference of
/// `apply_g(id, 4)` needs the concrete parameter types before the instance exists).
pub(crate) fn subst_for_infer(te: &TypeExpr, map: &HashMap<String, TypeExpr>) -> TypeExpr {
    let mut q: Vec<(String, Instantiation)> = Vec::new();
    let out = subst_ty(te, map, &mut q);
    for (mangled, inst) in q {
        sema_generic::record_inst(&mangled, inst);
    }
    out
}

fn subst_ty(
    te: &TypeExpr,
    map: &HashMap<String, TypeExpr>,
    queue: &mut Vec<(String, Instantiation)>,
) -> TypeExpr {
    match te {
        TypeExpr::Named(n, sp) => subst_name(n, *sp, map, queue, false)
            .unwrap_or_else(|| TypeExpr::Named(n.clone(), *sp)),
        TypeExpr::Ptr { mutable, reference, inner, span } => TypeExpr::Ptr {
            mutable: *mutable,
            reference: *reference,
            inner: Box::new(subst_ty(inner, map, queue)),
            span: *span,
        },
        TypeExpr::Array { elem, len, span } => TypeExpr::Array {
            elem: Box::new(subst_ty(elem, map, queue)),
            len: crate::const_param::bind_length(*len, map),
            span: *span,
        },
        TypeExpr::Fn { params, ret, span } => TypeExpr::Fn {
            params: params.iter().map(|p| subst_ty(p, map, queue)).collect(),
            ret: ret.as_ref().map(|r| Box::new(subst_ty(r, map, queue))),
            span: *span,
        },
        // Round TUPLES: `(T, T)` inside a template.
        TypeExpr::Tuple(elems, span) => TypeExpr::Tuple(
            elems.iter().map(|e| subst_ty(e, map, queue)).collect(),
            *span,
        ),
    }
}

/// Replaces one identifier: type parameter -> argument, instantiation name
/// (`Vec__T`) -> new instantiation name (`Vec__i32`, registered on the way).
fn subst_name(
    n: &str,
    sp: Span,
    map: &HashMap<String, TypeExpr>,
    queue: &mut Vec<(String, Instantiation)>,
    only_inst: bool,
) -> Option<TypeExpr> {
    if !only_inst {
        if let Some(t) = map.get(n) {
            return Some(with_span(t, sp));
        }
        if let Some(t) = crate::assoc::subst_path(n, sp, map) {
            return Some(with_span(&t, sp));
        }
        // r733: error union `E!T` inside a template (`-> AllocError!T`).
        if let Some(new) = crate::errors::pending_derive(n, |inner| subst_ty(inner, map, queue)) {
            return Some(TypeExpr::Named(new, sp));
        }
        // Round 53: `Gc[T]` and `GcWeak[T]` WITHIN ONE TEMPLATE.
        //
        // The parser turns those into the names `__gc#p:T` and `__gc#w:T`
        // (gc.rs::hook_type). Without this place the type resolution later
        // looks for a gc class called `T` and reports "unknown gc class
        // 'T'" — generic functions over Gc pointers were impossible that
        // way, and those are exactly what the type-safe surface of
        // `GcVec`/`GcMap` needs (`gcvec_append[T]`).
        //
        // Replaced is only what carries a NAME as its argument: `Gc[*mut u8]`
        // does not exist, the parser allows nothing but an identifier
        // there anyway.
        for pfx in [crate::gc::P_TY_PUB, crate::gc::P_WTYP_PUB] {
            if let Some(rest) = n.strip_prefix(pfx) {
                if let Some(TypeExpr::Named(concrete, _)) = map.get(rest) {
                    return Some(TypeExpr::Named(format!("{}{}", pfx, concrete), sp));
                }
                return None;
            }
        }
    }
    let inst = instantiation(n)?;
    let args: Vec<TypeExpr> = inst.args.iter().map(|a| subst_ty(a, map, queue)).collect();
    let new = mangle(&inst.base, &args);
    queue.push((
        new.clone(),
        Instantiation {
            base: inst.base.clone(),
            args,
            span: sp,
            is_abstract: false,
            is_fn: inst.is_fn,
        },
    ));
    Some(TypeExpr::Named(new, sp))
}

fn with_span(t: &TypeExpr, sp: Span) -> TypeExpr {
    match t {
        TypeExpr::Named(n, _) => TypeExpr::Named(n.clone(), sp),
        TypeExpr::Ptr { mutable, reference, inner, .. } => TypeExpr::Ptr {
            mutable: *mutable,
            reference: *reference,
            inner: inner.clone(),
            span: sp,
        },
        TypeExpr::Fn { params, ret, .. } => TypeExpr::Fn {
            params: params.clone(),
            ret: ret.clone(),
            span: sp,
        },
        TypeExpr::Array { elem, len, .. } => TypeExpr::Array {
            elem: elem.clone(),
            len: *len,
            span: sp,
        },
        TypeExpr::Tuple(elems, _) => TypeExpr::Tuple(elems.clone(), sp),
    }
}

/// Rewrite the name of a function or struct literal inside the body.
fn subst_call_name(
    n: &str,
    sp: Span,
    map: &HashMap<String, TypeExpr>,
    queue: &mut Vec<(String, Instantiation)>,
) -> String {
    // `size_of[T]()` inside a generic template: the type parameter sits
    // in the CALL NAME (`size_of$T`, see sizeof.rs) and has to be
    // substituted here as well — otherwise the type checker reports
    // "unknown type 'T'" as soon as the template is instantiated.
    if let Some(prefix) = crate::sizeof::prefix_of(n) {
        let param = &n[prefix.len()..];
        match map.get(param) {
            Some(TypeExpr::Named(concrete, _)) => return format!("{}{}", prefix, concrete),
            // Round TUPLES: `Vec[(i32, i32)]`, `Vec[*mut u8]` -- the call name
            // can only carry a name, so the type goes aside (sizeof.rs)
            Some(other) => return crate::sizeof::stash_type(prefix, other),
            None => {}
        }
    }
    match subst_name(n, sp, map, queue, true) {
        Some(TypeExpr::Named(new, _)) => new,
        _ => n.to_string(),
    }
}

pub(crate) fn subst_block(b: &mut Block, map: &HashMap<String, TypeExpr>, queue: &mut Vec<(String, Instantiation)>) {
    let mut inner: Option<HashMap<String, TypeExpr>> = None;
    for s in b.stmts.iter_mut() {
        subst_stmt(s, inner.as_ref().unwrap_or(map), queue);
        // a local of the same name hides a constant parameter from here on
        if let Stmt::Let { name, .. } = s {
            if map.get(name).and_then(crate::const_param::value_of).is_some() {
                inner.get_or_insert_with(|| map.clone()).remove(name);
            }
        }
    }
}

fn subst_stmt(s: &mut Stmt, map: &HashMap<String, TypeExpr>, queue: &mut Vec<(String, Instantiation)>) {
    match s {
        Stmt::Defer(inner, _, _) => subst_stmt(inner, map, queue),
        Stmt::Let { ty, init, .. } => {
            if let Some(t) = ty.as_mut() {
                *t = subst_ty(t, map, queue);
            }
            subst_expr(init, map, queue);
        }
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            subst_expr(target, map, queue);
            subst_expr(value, map, queue);
        }
        // ROUND 70: the step has no value expression.
        Stmt::Step { target, .. } => subst_expr(target, map, queue),
        Stmt::If { cond, then, els, .. } => {
            subst_expr(cond, map, queue);
            subst_block(then, map, queue);
            if let Some(e) = els.as_mut() {
                subst_stmt(e, map, queue);
            }
        }
        Stmt::While { cond, body, .. } => {
            subst_expr(cond, map, queue);
            subst_block(body, map, queue);
        }
        Stmt::For { start, end, body, .. } => {
            subst_expr(start, map, queue);
            subst_expr(end, map, queue);
            subst_block(body, map, queue);
        }
        Stmt::Return { value, .. } => {
            if let Some(e) = value.as_mut() {
                subst_expr(e, map, queue);
            }
        }
        Stmt::Expr(e) => subst_expr(e, map, queue),
        Stmt::Block(b) => subst_block(b, map, queue),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

pub(crate) fn subst_expr(e: &mut Expr, map: &HashMap<String, TypeExpr>, queue: &mut Vec<(String, Instantiation)>) {
    let sp = e.span;
    match &mut e.kind {
        ExprKind::Named(_, v, _) => subst_expr(v, map, queue),
        // ROUND IFEXPR
        ExprKind::IfElse(c, a, b) => {
            subst_expr(c, map, queue);
            subst_expr(a, map, queue);
            subst_expr(b, map, queue);
        }
        ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Bool(_) => {}
        // r718: `id[T]` as a value is the Ident of the mangled instance.
        ExprKind::Ident(name) => {
            if let Some(v) = map.get(name.as_str()).and_then(crate::const_param::value_of) {
                crate::const_param::bind_value(e, v);
            } else if instantiation(name).is_some() {
                *name = subst_call_name(name, sp, map, queue);
            }
        }
        // ROUND 70: the text literal carries its array literal inside.
        ExprKind::Text(_, inner) => subst_expr(inner, map, queue),
        // Round 58: a closure inside a template is refused by
        // `check_bare_expr`; the types are substituted anyway, so that a
        // follow-up error stays readable.
        ExprKind::Lambda(d) => {
            for p in d.params.iter_mut() {
                p.ty = subst_ty(&p.ty, map, queue);
            }
            if let Some(t) = d.ret.as_mut() {
                *t = subst_ty(t, map, queue);
            }
            subst_block(&mut d.body, map, queue);
        }
        ExprKind::Unary(_, i) => subst_expr(i, map, queue),
        ExprKind::Binary(_, a, b) => {
            subst_expr(a, map, queue);
            subst_expr(b, map, queue);
        }
        ExprKind::Field(b, _, _) => subst_expr(b, map, queue),
        ExprKind::Index(b, i) => {
            subst_expr(b, map, queue);
            subst_expr(i, map, queue);
        }
        ExprKind::Call(name, args, _) => {
            if let Some(idx) = crate::sema_match::match_index_of(name) {
                *name = crate::mono_match::clone_substituted(idx, map, queue);
                return;
            }
            *name = subst_call_name(name, sp, map, queue);
            for a in args.iter_mut() {
                subst_expr(a, map, queue);
            }
        }
        ExprKind::Syscall(args) => {
            for a in args.iter_mut() {
                subst_expr(a, map, queue);
            }
        }
        ExprKind::Cast(i, te) => {
            subst_expr(i, map, queue);
            *te = subst_ty(te, map, queue);
        }
        ExprKind::StructLit(name, fields, _) => {
            *name = subst_call_name(name, sp, map, queue);
            for (_, fe, _) in fields.iter_mut() {
                subst_expr(fe, map, queue);
            }
        }
        ExprKind::ArrayLit(els) => {
            for el in els.iter_mut() {
                subst_expr(el, map, queue);
            }
        }
        ExprKind::ArrayRepeat(value, count) => {
            subst_expr(value, map, queue);
            let constant = match &count.kind {
                ExprKind::Ident(n) => map.get(n).and_then(crate::const_param::value_of),
                _ => None,
            };
            // a repeat count stays a plain number
            match constant {
                Some(v) => count.kind = ExprKind::Int(v.into()),
                None => subst_expr(count, map, queue),
            }
        }
    }
}

// ---------------------------------------------------------------- Renumbering

pub(crate) fn renumber_block(b: &mut Block, next: &mut u32) {
    for s in b.stmts.iter_mut() {
        renumber_stmt(s, next);
    }
}

fn renumber_stmt(s: &mut Stmt, next: &mut u32) {
    match s {
        Stmt::Defer(inner, _, _) => renumber_stmt(inner, next),
        Stmt::Let { init, .. } => renumber_expr(init, next),
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            renumber_expr(target, next);
            renumber_expr(value, next);
        }
        // ROUND 70: the step has no value expression.
        Stmt::Step { target, .. } => renumber_expr(target, next),
        Stmt::If { cond, then, els, .. } => {
            renumber_expr(cond, next);
            renumber_block(then, next);
            if let Some(e) = els.as_mut() {
                renumber_stmt(e, next);
            }
        }
        Stmt::While { cond, body, .. } => {
            renumber_expr(cond, next);
            renumber_block(body, next);
        }
        Stmt::For { start, end, body, .. } => {
            renumber_expr(start, next);
            renumber_expr(end, next);
            renumber_block(body, next);
        }
        Stmt::Return { value, .. } => {
            if let Some(e) = value.as_mut() {
                renumber_expr(e, next);
            }
        }
        Stmt::Expr(e) => renumber_expr(e, next),
        Stmt::Block(b) => renumber_block(b, next),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

pub(crate) fn renumber_expr(e: &mut Expr, next: &mut u32) {
    e.id = *next;
    *next += 1;
    match &mut e.kind {
        ExprKind::Named(_, v, _) => renumber_expr(v, next),
        // ROUND IFEXPR
        ExprKind::IfElse(c, a, b) => {
            renumber_expr(c, next);
            renumber_expr(a, next);
            renumber_expr(b, next);
        }
        ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Bool(_) | ExprKind::Ident(_) => {}
        // ROUND 70: the text literal carries its array literal inside.
        ExprKind::Text(_, inner) => renumber_expr(inner, next),
        ExprKind::Lambda(d) => {
            // r716: each instance of a template needs its OWN closure function
            if FRESH_LAMBDA.with(|f| f.get()) {
                d.id = crate::fnval::next_lambda_id();
            }
            renumber_block(&mut d.body, next)
        }
        ExprKind::Unary(_, i) => renumber_expr(i, next),
        ExprKind::Binary(_, a, b) => {
            renumber_expr(a, next);
            renumber_expr(b, next);
        }
        ExprKind::Field(b, _, _) => renumber_expr(b, next),
        ExprKind::Index(b, i) => {
            renumber_expr(b, next);
            renumber_expr(i, next);
        }
        ExprKind::Call(name, args, _) => {
            if let Some(idx) = crate::sema_match::match_index_of(name) {
                crate::mono_match::renumber_fresh(idx, next);
            }
            for a in args.iter_mut() {
                renumber_expr(a, next);
            }
        }
        ExprKind::Syscall(args) => {
            for a in args.iter_mut() {
                renumber_expr(a, next);
            }
        }
        ExprKind::Cast(i, _) => renumber_expr(i, next),
        ExprKind::StructLit(_, fields, _) => {
            for (_, fe, _) in fields.iter_mut() {
                renumber_expr(fe, next);
            }
        }
        ExprKind::ArrayLit(els) => {
            for el in els.iter_mut() {
                renumber_expr(el, next);
            }
        }
        ExprKind::ArrayRepeat(v, n) => {
            renumber_expr(v, next);
            renumber_expr(n, next);
        }
    }
}

// --------------------------------------------------- generic names without []

struct BareUses {
    /// Position, message, and whether type inference may still fill the arguments in.
    found: Vec<(Span, String, bool)>,
    /// Names bound around the current position: a local of function type shadows a
    /// generic function of the same name.
    locals: Vec<String>,
}

fn check_bare_uses(prog: &Program, dg: &mut Diags, inferable: bool) {
    let mut err = BareUses { found: Vec::new(), locals: Vec::new() };
    for f in &prog.funcs {
        err.locals = f.params.iter().map(|p| p.name.clone()).collect();
        for p in &f.params {
            check_bare_ty(&p.ty, &mut err);
        }
        if let Some(r) = &f.ret {
            check_bare_ty(r, &mut err);
        }
        check_bare_block(&f.body, &mut err);
    }
    for s in &prog.structs {
        for (_, te, _) in &s.fields {
            check_bare_ty(te, &mut err);
        }
    }
    for (sp, msg, by_inference) in err.found {
        if by_inference == inferable {
            dg.error(sp, msg);
        }
    }
}

fn check_bare_ty(te: &TypeExpr, out: &mut BareUses) {
    match te {
        TypeExpr::Named(n, sp) => {
            if is_generic_struct(n) {
                out.found.push((
                    *sp,
                    format!("generic struct '{}' needs type arguments, e.g. '{}[i32]'", n, n),
                    false,
                ));
            }
        }
        TypeExpr::Ptr { inner, .. } => check_bare_ty(inner, out),
        TypeExpr::Fn { params, ret, .. } => {
            for p in params {
                check_bare_ty(p, out);
            }
            if let Some(r) = ret {
                check_bare_ty(r, out);
            }
        }
        TypeExpr::Array { elem, .. } => check_bare_ty(elem, out),
        TypeExpr::Tuple(elems, _) => {
            for e in elems {
                check_bare_ty(e, out);
            }
        }
    }
}

fn check_bare_block(b: &Block, out: &mut BareUses) {
    let outer = out.locals.len();
    for s in &b.stmts {
        check_bare_stmt(s, out);
    }
    out.locals.truncate(outer);
}

fn check_bare_stmt(s: &Stmt, out: &mut BareUses) {
    match s {
        Stmt::Defer(inner, _, _) => check_bare_stmt(inner, out),
        Stmt::Let { name, ty, init, .. } => {
            if let Some(t) = ty {
                check_bare_ty(t, out);
            }
            check_bare_expr(init, out);
            out.locals.push(name.clone());
        }
        Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
            check_bare_expr(target, out);
            check_bare_expr(value, out);
        }
        // ROUND 70: the step has no value expression.
        Stmt::Step { target, .. } => check_bare_expr(target, out),
        Stmt::If { cond, then, els, .. } => {
            check_bare_expr(cond, out);
            check_bare_block(then, out);
            if let Some(e) = els {
                check_bare_stmt(e, out);
            }
        }
        Stmt::While { cond, body, .. } => {
            check_bare_expr(cond, out);
            check_bare_block(body, out);
        }
        Stmt::For { name, start, end, body, .. } => {
            check_bare_expr(start, out);
            check_bare_expr(end, out);
            out.locals.push(name.clone());
            check_bare_block(body, out);
            out.locals.pop();
        }
        Stmt::Return { value, .. } => {
            if let Some(e) = value {
                check_bare_expr(e, out);
            }
        }
        Stmt::Expr(e) => check_bare_expr(e, out),
        Stmt::Block(b) => check_bare_block(b, out),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

fn check_bare_expr(e: &Expr, out: &mut BareUses) {
    match &e.kind {
        ExprKind::Named(_, v, _) => check_bare_expr(v, out),
        // ROUND IFEXPR
        ExprKind::IfElse(c, a, b) => {
            check_bare_expr(c, out);
            check_bare_expr(a, out);
            check_bare_expr(b, out);
        }
        ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Bool(_) | ExprKind::Ident(_) => {}
        // ROUND 70: the text literal carries its array literal inside.
        ExprKind::Text(_, inner) => check_bare_expr(inner, out),
        // Round 58: a closure body carries types like any other body.
        ExprKind::Lambda(d) => {
            for p in &d.params {
                check_bare_ty(&p.ty, out);
            }
            if let Some(r) = &d.ret {
                check_bare_ty(r, out);
            }
            let outer = out.locals.len();
            out.locals.extend(d.params.iter().map(|p| p.name.clone()));
            check_bare_block(&d.body, out);
            out.locals.truncate(outer);
        }
        ExprKind::Unary(_, i) => check_bare_expr(i, out),
        ExprKind::Binary(_, a, b) => {
            check_bare_expr(a, out);
            check_bare_expr(b, out);
        }
        ExprKind::Field(b, _, _) => check_bare_expr(b, out),
        ExprKind::Index(b, i) => {
            check_bare_expr(b, out);
            check_bare_expr(i, out);
        }
        ExprKind::Call(name, args, nspan) => {
            if is_generic_fn(name) && !out.locals.contains(name) {
                out.found.push((
                    *nspan,
                    format!(
                        "generic function '{}' needs type arguments, e.g. '{}[i32](..)'",
                        name, name
                    ),
                    true,
                ));
            }
            for a in args {
                check_bare_expr(a, out);
            }
        }
        ExprKind::Syscall(args) => {
            for a in args {
                check_bare_expr(a, out);
            }
        }
        ExprKind::Cast(i, te) => {
            check_bare_expr(i, out);
            check_bare_ty(te, out);
        }
        ExprKind::StructLit(name, fields, nspan) => {
            if is_generic_struct(name) {
                out.found.push((
                    *nspan,
                    format!("generic struct '{}' needs type arguments, e.g. '{}[i32]'", name, name),
                    true,
                ));
            }
            for (_, fe, _) in fields {
                check_bare_expr(fe, out);
            }
        }
        ExprKind::ArrayLit(els) => {
            for el in els {
                check_bare_expr(el, out);
            }
        }
        ExprKind::ArrayRepeat(v, n) => {
            check_bare_expr(v, out);
            check_bare_expr(n, out);
        }
    }
}
