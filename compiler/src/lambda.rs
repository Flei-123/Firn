// SPDX-License-Identifier: MPL-2.0
//! **r715 -- lambda sugar** (`docs/CLOSURES.md`, "Lambda sugar").
//!
//! ```text
//! sort_stable_by(v, |a, b| (*a).x < (*b).x)        // expression body
//! apply(|x| { return x + 1 })                      // block body
//! let f: fn(i32) -> i32 = |x| x * 2                // expected type from the let
//! let g = |x: i32, y: i32| -> i32 x + y            // fully typed, no context needed
//! try gc |x| x + n                                 // capturing form (heap record)
//! ```
//!
//! The parser (`hook_primary`) produces an ordinary `ExprKind::Lambda` whose
//! untyped parameters carry the marker type `__infer` and whose result is the
//! marker `__lam_expr` (expression body, one `Stmt::Expr`) or `__lam_blk`
//! (block body). `apply` runs after the monomorphization and the default
//! arguments (every callee has its final name) and BEFORE the type checker:
//! it finds the expected `fn(..) -> R` type -- parameter of a plain function
//! or method call, `let x: T`, `return`, struct literal field -- replaces
//! the markers and turns an expression body into `return <expr>`. Afterwards
//! the lambda is exactly `fn(x: T) -> R { .. }` and nothing behind this pass
//! knows about the sugar.
//!
//! A lambda without a usable expected type is an error with a hint.

use crate::ast::*;
use crate::diag::{Diags, Span};
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::fx::{HashMap, HashSet};
use crate::generic_method::{self, Probe};

const INFER: &str = "__infer";
const RET_EXPR: &str = "__lam_expr";
const RET_BLK: &str = "__lam_blk";

fn is_marker_ret(t: &Option<TypeExpr>) -> Option<&'static str> {
    match t {
        Some(TypeExpr::Named(n, _)) if n == RET_EXPR => Some(RET_EXPR),
        Some(TypeExpr::Named(n, _)) if n == RET_BLK => Some(RET_BLK),
        _ => None,
    }
}

/// Is this the type of an untyped lambda parameter?
pub(crate) fn is_infer(t: &TypeExpr) -> bool {
    matches!(t, TypeExpr::Named(n, _) if n == INFER)
}

fn has_marker(d: &LambdaDecl) -> bool {
    is_marker_ret(&d.ret).is_some() || d.params.iter().any(|p| is_infer(&p.ty))
}

/// The expression whose type is the result of an unfinished lambda.
pub(crate) fn result_expr(d: &LambdaDecl) -> Option<&Expr> {
    match is_marker_ret(&d.ret)? {
        RET_EXPR => match d.body.stmts.last() {
            Some(Stmt::Expr(e)) => Some(e),
            _ => None,
        },
        _ => first_return_value(&d.body),
    }
}

// ------------------------------------------------------------------ parser

fn starts_lambda(k: &TokKind) -> bool {
    matches!(k, TokKind::Pipe | TokKind::OrOr)
}

/// `// HOOK lambda` in `parser::primary`: `|a, b: T| [-> R] expr|{ block }`,
/// also `gc |..| ..`. A `|` at the START of an operand cannot be anything
/// else (bit-or is infix, `catch |e|` is parsed behind the operand).
pub(crate) fn hook_primary(p: &mut Parser) -> Option<Expr> {
    let heap = match p.kind() {
        k if starts_lambda(k) => false,
        TokKind::Ident(n) if n == "gc" => {
            if !matches!(p.toks.get(p.pos + 1).map(|t| &t.kind), Some(k) if starts_lambda(k)) {
                return None;
            }
            true
        }
        _ => return None,
    };
    let start = p.span();
    if heap {
        p.bump();
    }
    let mut params: Vec<Param> = Vec::new();
    let mut patterns: Vec<crate::tuple_sugar::ParamPattern> = Vec::new();
    if matches!(p.kind(), TokKind::OrOr) {
        p.bump(); // `||`: no parameters
    } else {
        p.bump(); // `|`
        while !matches!(p.kind(), TokKind::Pipe) {
            let (name, nsp) = if p.at(&TokKind::LParen) {
                match crate::tuple_sugar::param(p) {
                    Some((sp, pattern)) => {
                        let name = pattern.0.clone();
                        patterns.push(pattern);
                        (name, sp)
                    }
                    None => return Some(p.broken_expr(start)),
                }
            } else {
                match p.ident("as a lambda parameter") {
                    Some(x) => x,
                    None => return Some(p.broken_expr(start)),
                }
            };
            let ty = if p.eat(&TokKind::Colon) {
                match p.parse_type() {
                    Some(t) => t,
                    None => return Some(p.broken_expr(start)),
                }
            } else {
                TypeExpr::Named(INFER.to_string(), nsp)
            };
            params.push(Param { name, ty, span: nsp, refk: 0, default: None, lent_pointer: false });
            if !p.eat(&TokKind::Comma) {
                break;
            }
        }
        if !p.expect(TokKind::Pipe, "after the parameters of a lambda") {
            return Some(p.broken_expr(start));
        }
    }
    let mut ret: Option<TypeExpr> = None;
    if p.eat(&TokKind::Arrow) {
        match p.parse_type() {
            Some(t) => ret = Some(t),
            None => return Some(p.broken_expr(start)),
        }
    }
    let saved = p.no_struct_lit;
    let (body, ret) = if p.at(&TokKind::LBrace) {
        p.no_struct_lit = false;
        let saved_ret = std::mem::replace(&mut p.cur_ret, ret.clone());
        let b = p.block("of a lambda");
        p.cur_ret = saved_ret;
        p.no_struct_lit = saved;
        let r = ret.or(Some(TypeExpr::Named(RET_BLK.to_string(), start)));
        (b, r)
    } else {
        p.no_q += 1;
        let outer_hoist = std::mem::take(&mut p.hoist);
        let e = p.expr();
        let mut stmts = std::mem::replace(&mut p.hoist, outer_hoist);
        p.no_q -= 1;
        let sp = e.span;
        stmts.push(match ret {
            Some(_) => Stmt::Return { value: Some(e), span: sp },
            None => Stmt::Expr(e),
        });
        let b = Block { stmts, span: sp, end: sp };
        let r = ret.or(Some(TypeExpr::Named(RET_EXPR.to_string(), start)));
        (b, r)
    };
    let mut body = body;
    crate::tuple_sugar::bind_params(p, patterns, &mut body);
    let span = Parser::join(start, body.span);
    let d = LambdaDecl { id: crate::fnval::next_lambda_id(), heap, params, ret, body, span };
    Some(p.mk(span, ExprKind::Lambda(Box::new(d))))
}

// -------------------------------------------------------------------- pass

pub(crate) struct Cx<'a> {
    pub(crate) sigs: &'a crate::fntable::FnMap<Vec<TypeExpr>>,
    msigs: &'a HashMap<String, Vec<Vec<TypeExpr>>>,
    fields: &'a HashMap<String, HashMap<String, TypeExpr>>,
    /// result type per function name (for `let x = f()`)
    rets: &'a HashMap<String, TypeExpr>,
    /// element type per instantiated `Vec__..` (r740: `v[i] = |x| ..`)
    elems: &'a HashMap<String, TypeExpr>,
    /// the print wrappers of the prelude (printany.rs)
    printers: &'a HashSet<String>,
    /// type per static / const (r742: `s.f = |x| ..` on a module static)
    globals: &'a HashMap<String, TypeExpr>,
    /// functions whose first parameter is `self` (r742: `Type.m` as a value)
    methods: &'a HashSet<String>,
    /// block scopes of the current function, innermost last (r742). `None` = a
    /// local whose type is not evident; it still SHADOWS an outer one.
    scopes: Vec<HashMap<String, Option<TypeExpr>>>,
    ret: Option<TypeExpr>,
    /// r742b: result types of instances inferred in this round (`apply_g(id, 4)`)
    pub(crate) inst_rets: HashMap<String, TypeExpr>,
    /// r742: an instance was recorded while inferring `apply(id, 4)` -> expand again
    pub(crate) pending: bool,
    /// r1746: a call of a generic method needs an answer of the type checker
    pub(crate) unsolved: bool,
    /// r1746: the type checker had no more answers
    pub(crate) last_round: bool,
    strong_only: bool,
    /// r750: next free ExprId (bound method values build new expressions)
    pub(crate) next: u32,
    /// r751: untyped comprehensions of the current function: hidden variable -> (collection
    /// type, instance name of the `*_new` function) once the element type is inferred
    coll_res: HashMap<String, (TypeExpr, String)>,
    /// r751: comprehensions whose element type could not be inferred (error already reported)
    coll_failed: HashSet<String>,
    /// r751: element type per `Vec` instance created by an inferred comprehension
    new_elems: HashMap<String, TypeExpr>,
    pub(crate) probe: Option<&'a Probe>,
    pub(crate) dg: &'a mut Diags,
}

/// Looks `n` up from the innermost block outwards. `Some(None)` = a local of
/// unknown type, `None` = no local of that name.
fn lookup(cx: &Cx, n: &str) -> Option<Option<TypeExpr>> {
    cx.scopes.iter().rev().find_map(|s| s.get(n).cloned())
}

fn declare(cx: &mut Cx, n: &str, t: Option<TypeExpr>) {
    if let Some(s) = cx.scopes.last_mut() {
        s.insert(n.to_string(), t);
    }
}

pub(crate) fn strip(t: TypeExpr) -> TypeExpr {
    match t {
        TypeExpr::Ptr { inner, .. } => strip(*inner),
        t => t,
    }
}

fn mkx(cx: &mut Cx, span: Span, kind: ExprKind) -> Expr {
    let id = cx.next;
    cx.next += 1;
    Expr { id, span, kind }
}

/// r750: `x.m` (a method of `x`'s struct, no call) -> the closure
/// `gc |a0, ..| x.m(a0, ..)`; the record captures the receiver pointer `x`.
/// `None` = `e` is no bound method; `Some(None)` = error reported.
fn bound_method(cx: &mut Cx, e: &Expr) -> Option<Option<Expr>> {
    let (inner, m) = match &e.kind {
        ExprKind::Field(i, m, _) => (i, m.clone()),
        _ => return None,
    };
    let recv_t = expr_ty(cx, inner)?;
    let is_ptr = matches!(recv_t, TypeExpr::Ptr { .. });
    let s = match strip(recv_t) {
        TypeExpr::Named(s, _) => s,
        _ => return None,
    };
    if cx.fields.get(&s).map_or(false, |fs| fs.contains_key(&m)) {
        return None;
    }
    let f = format!("{}__{}", s, m);
    if !cx.methods.contains(&f) {
        return None;
    }
    let name = match &inner.kind {
        ExprKind::Ident(n) if !n.contains('.') => n.clone(),
        _ => {
            cx.dg.error_note(
                e.span,
                format!("method '{}' of '{}' used as a value: the receiver must be a plain variable", m, s),
                "bind the receiver first: `let r = <expr>` and write `try r.m`",
            );
            return Some(None);
        }
    };
    if !is_ptr {
        cx.dg.error_note(
            e.span,
            format!("method '{}' of '{}' used as a value: the receiver '{}' is not a pointer", m, s, name),
            "the closure captures one word; pass a pointer (`p: *mut T`) or a Gc[T], or write `Type.m` (receiver as first argument)",
        );
        return Some(None);
    }
    let ptys = cx.sigs.get(&f)?.clone();
    let ret = cx.rets.get(&f).cloned();
    let sp = e.span;
    let mut params: Vec<Param> = Vec::new();
    let mut args: Vec<Expr> = vec![(**inner).clone()];
    for (i, t) in ptys.iter().skip(1).enumerate() {
        let pn = format!("__bm_a{}", i);
        params.push(Param { name: pn.clone(), ty: t.clone(), span: sp, refk: 0, default: None, lent_pointer: false });
        args.push(mkx(cx, sp, ExprKind::Ident(pn)));
    }
    let call = mkx(cx, sp, ExprKind::Call(format!("{}{}", crate::impls::P_CALL, m), args, sp));
    let stmt = match ret {
        Some(_) => Stmt::Return { value: Some(call), span: sp },
        None => Stmt::Expr(call),
    };
    let body = Block { stmts: vec![stmt], span: sp, end: sp };
    let d = LambdaDecl { id: crate::fnval::next_lambda_id(), heap: true, params, ret, body, span: sp };
    Some(Some(mkx(cx, sp, ExprKind::Lambda(Box::new(d)))))
}

/// The declared type of an assignment target / local, as far as it is
/// evident without a type check (r740). `None` = unknown.
pub(crate) fn expr_ty(cx: &Cx, e: &Expr) -> Option<TypeExpr> {
    match &e.kind {
        ExprKind::Ident(n) => match lookup(cx, n) {
            Some(t) => t,
            None => cx.globals.get(n).cloned(),
        },
        ExprKind::StructLit(n, _, _) => Some(TypeExpr::Named(n.clone(), e.span)),
        ExprKind::Cast(_, t) => Some(t.clone()),
        ExprKind::Unary(UnOp::AddrOf, a) => {
            let inner = expr_ty(cx, a)?;
            Some(TypeExpr::Ptr { mutable: true, reference: false, inner: Box::new(inner), span: e.span })
        }
        // r742: `let x = obj.method(); x.f = |a| ..` -- the receiver type picks `Type__method`
        ExprKind::Call(n, args, _) if crate::impls::method_name(n).is_some() => {
            let m = crate::impls::method_name(n)?;
            let recv = strip(expr_ty(cx, args.first()?)?);
            match recv {
                TypeExpr::Named(s, _) => {
                    let f = format!("{}__{}", s, m);
                    cx.rets.get(&f).or_else(|| cx.inst_rets.get(&f)).cloned()
                }
                _ => None,
            }
        }
        // `try f()`: the payload of the error union
        ExprKind::Call(n, args, _) if n == crate::errors::TRY_NAME && args.len() == 1 => {
            match expr_ty(cx, &args[0])? {
                TypeExpr::Named(u, _) => crate::errors::pending_inner(&u).map(|x| x.1),
                _ => None,
            }
        }
        ExprKind::Call(n, _, _) => match lookup(cx, n) {
            Some(Some(TypeExpr::Fn { ret, .. })) => ret.map(|r| *r),
            _ => cx.rets.get(n).or_else(|| cx.inst_rets.get(n)).cloned(),
        },
        ExprKind::Unary(UnOp::Deref, a) => match expr_ty(cx, a)? {
            TypeExpr::Ptr { inner, .. } => Some(*inner),
            _ => None,
        },
        ExprKind::Field(a, f, _) => match strip(expr_ty(cx, a)?) {
            // an instance inferred in this round is not expanded yet: ask its template
            TypeExpr::Named(s, _) => match cx.fields.get(&s) {
                Some(fields) => fields.get(f).cloned(),
                None => crate::struct_infer::field_types(&s).remove(f),
            },
            _ => None,
        },
        ExprKind::Index(a, _) => match strip(expr_ty(cx, a)?) {
            TypeExpr::Array { elem, .. } => Some(*elem),
            TypeExpr::Named(m, _) => cx.elems.get(&m).or_else(|| cx.new_elems.get(&m)).cloned(),
            _ => None,
        },
        _ => None,
    }
}

/// r751: the type of an element expression of a comprehension, as far as it is evident
/// without the type checker. (strong, weak): `weak` = a literal default (`1` -> i32);
/// a strong type of one operand wins over the weak default of the other.
fn val_ty(cx: &Cx, e: &Expr) -> (Option<TypeExpr>, Option<TypeExpr>) {
    let named = |n: &str| Some(TypeExpr::Named(n.to_string(), e.span));
    match &e.kind {
        ExprKind::Int(_) => (None, named("i32")),
        ExprKind::Float(..) => (None, named("f64")),
        ExprKind::FloatF32(_) => (named("f32"), None),
        ExprKind::Bool(_) => (named("bool"), None),
        ExprKind::Text(false, _) => (named(crate::strtype::NAME), None),
        ExprKind::Cast(_, t) => (Some(t.clone()), None),
        ExprKind::StructLit(n, _, _) if n == crate::ast::TUPLE_LIT => (None, None),
        ExprKind::Unary(UnOp::Neg, a) | ExprKind::Unary(UnOp::BitNot, a) => val_ty(cx, a),
        ExprKind::Unary(UnOp::Not, _) => (named("bool"), None),
        ExprKind::Binary(op, a, b) => match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::LAnd | BinOp::LOr => {
                (named("bool"), None)
            }
            BinOp::Shl | BinOp::Shr => val_ty(cx, a),
            _ => {
                let (s1, w1) = val_ty(cx, a);
                let (s2, w2) = val_ty(cx, b);
                (s1.or(s2), w1.or(w2))
            }
        },
        ExprKind::IfElse(_, a, b) => {
            let (s1, w1) = val_ty(cx, a);
            let (s2, w2) = val_ty(cx, b);
            (s1.or(s2), w1.or(w2))
        }
        ExprKind::Unary(UnOp::AddrOf, a) if matches!(a.kind, ExprKind::ArrayLit(_) | ExprKind::ArrayRepeat(..)) => {
            crate::const_param::reference_ty(val_ty(cx, a), e.span)
        }
        ExprKind::ArrayLit(_) | ExprKind::ArrayRepeat(..) => crate::const_param::array_ty(e, |first| val_ty(cx, first)),
        _ => (expr_ty(cx, e), None),
    }
}

/// `let n = 5` fixes the type at once (`i32`, `f64`), so later inference may rely on it.
fn literal_default(cx: &Cx, e: &Expr) -> Option<TypeExpr> {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(..) => val_ty(cx, e).1,
        ExprKind::Unary(UnOp::Neg, a) => literal_default(cx, a),
        _ => None,
    }
}

/// r751: the element type of the comprehension that pushes `args` through `__coll_add_<kind>`.
fn coll_elem_ty(cx: &Cx, kind: &str, args: &[Expr]) -> Option<TypeExpr> {
    let e = if kind == "dict" { args.get(2)? } else { args.get(1)? };
    let (s, w) = val_ty(cx, e);
    s.or(w)
}

fn is_coll_marker(t: &Option<TypeExpr>) -> bool {
    matches!(t, Some(TypeExpr::Named(n, _)) if n == crate::collsugar::INFER_COLL)
}

fn error_coll(cx: &mut Cx, sp: Span) {
    cx.dg.error_note(
        sp,
        "a comprehension needs a declared collection type",
        "the element type is not evident here: write `let xs: Vec[T] = [e for x in v]` (or `return [..]` in a function returning `Vec[T]`)",
    );
}

/// r751: `__coll_add_<kind>(&x, ..)` -- the element type is known now: name the instances
/// `vec_push[T]` / `Vec[T]` ..., record them (expanded by `mono::expand_late`) and tell the
/// block that owns `let x`.
fn coll_push(cx: &mut Cx, name: &mut String, args: &[Expr], sp: Span) {
    let kind = name[crate::collsugar::COLL_ADD.len()..].to_string();
    let target = match args.first().map(|a| &a.kind) {
        Some(ExprKind::Unary(UnOp::AddrOf, a)) => match &a.kind {
            ExprKind::Ident(n) => n.clone(),
            _ => return,
        },
        _ => return,
    };
    let t = match coll_elem_ty(cx, &kind, args) {
        Some(t) => t,
        None => {
            if cx.coll_failed.insert(target) {
                error_coll(cx, sp);
            }
            return;
        }
    };
    let (base, new_fn, add_fn) = match kind.as_str() {
        "dict" => ("Dict", "dict_new", "dict_set"),
        "set" => ("Set", "set_new", "set_put"),
        _ => ("Vec", "vec_new", "vec_push"),
    };
    let targs = vec![t.clone()];
    let sty = crate::sema_generic::mangle(base, &targs);
    let nfn = crate::sema_generic::mangle(new_fn, &targs);
    let afn = crate::sema_generic::mangle(add_fn, &targs);
    let rec = |m: &str, b: &str, is_fn: bool| {
        crate::sema_generic::record_inst(
            m,
            crate::sema_generic::Instantiation {
                base: b.to_string(),
                args: targs.clone(),
                span: sp,
                is_abstract: false,
                is_fn,
            },
        )
    };
    rec(&sty, base, false);
    rec(&nfn, new_fn, true);
    rec(&afn, add_fn, true);
    *name = afn;
    let cty = TypeExpr::Named(sty.clone(), sp);
    if base == "Vec" {
        cx.new_elems.insert(sty, t);
    }
    if let Some(sc) = cx.scopes.iter_mut().rev().find(|s| s.contains_key(&target)) {
        sc.insert(target.clone(), Some(cty.clone()));
    }
    cx.coll_res.insert(target, (cty, nfn));
    cx.pending = true;
}

/// r742b: `e` is the NAME of a generic fn used as a value (`id`, `mod.id`) -> its template name.
fn generic_fn_value(cx: &Cx, e: &Expr) -> Option<String> {
    let n = match &e.kind {
        ExprKind::Ident(n) => n,
        _ => return None,
    };
    if lookup(cx, n).is_some() || cx.globals.contains_key(n) {
        return None;
    }
    let base = match n.split_once('.') {
        Some((_, f)) if crate::sema_generic::is_generic_fn(f) => f.to_string(),
        _ => n.clone(),
    };
    if crate::sema_generic::is_generic_fn(&base) {
        Some(base)
    } else {
        None
    }
}

/// r742b: the type of a call argument, for inferring the type parameters of a
/// generic callee. (strong, weak): `weak` = a literal default.
pub(crate) fn arg_ty(cx: &Cx, e: &Expr) -> (Option<TypeExpr>, Option<TypeExpr>) {
    let named = |n: &str| Some(TypeExpr::Named(n.to_string(), e.span));
    match &e.kind {
        ExprKind::Int(_) => (None, named("i32")),
        ExprKind::Float(..) => (None, named("f64")),
        ExprKind::FloatF32(_) => (named("f32"), None),
        ExprKind::Bool(_) => (named("bool"), None),
        ExprKind::Unary(UnOp::Neg, a) => arg_ty(cx, a),
        ExprKind::Ident(n) if lookup(cx, n).is_none() && !cx.globals.contains_key(n) => {
            // a plain function used as a value: its signature is the type
            match (cx.sigs.get(n), cx.rets.get(n)) {
                (Some(ps), r) => (
                    Some(TypeExpr::Fn { params: ps.clone(), ret: r.map(|r| Box::new(r.clone())), span: e.span }),
                    None,
                ),
                _ => (None, None),
            }
        }
        _ => val_ty(cx, e),
    }
}

fn infer_enum_ctor(cx: &mut Cx, id: crate::ast::ExprId, at: Span, name: &str, args: &[Expr]) {
    let tys: Vec<(Option<TypeExpr>, Option<TypeExpr>)> = args.iter().map(|a| arg_ty(cx, a)).collect();
    let strong: Vec<Option<TypeExpr>> = tys.iter().map(|t| t.0.clone()).collect();
    let weak: Vec<Option<TypeExpr>> = tys.iter().map(|t| t.1.clone()).collect();
    if crate::generic_enum::infer_ctor(id, at, name, &strong, &weak) {
        cx.pending = true;
    }
}

fn ty_key(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Named(n, _) => n.clone(),
        TypeExpr::Ptr { reference: true, inner, .. } => format!("&{}", ty_key(inner)),
        TypeExpr::Ptr { mutable, inner, .. } => format!("*{}{}", if *mutable { "mut " } else { "" }, ty_key(inner)),
        TypeExpr::Array { elem, len, .. } => format!("[{}; {}]", ty_key(elem), len),
        TypeExpr::Fn { params, ret, .. } => format!(
            "fn({}){}",
            params.iter().map(ty_key).collect::<Vec<_>>().join(","),
            ret.as_ref().map(|r| format!("->{}", ty_key(r))).unwrap_or_default()
        ),
        TypeExpr::Tuple(v, _) => format!("({})", v.iter().map(ty_key).collect::<Vec<_>>().join(",")),
    }
}

pub fn apply(prog: &mut Program, dg: &mut Diags) {
    let mut probe = crate::fmtstr::has_method_builder_arg(prog).then(|| ask_checker(prog));
    let mut todo: Vec<usize> = (0..prog.funcs.len()).collect();
    let mut first = true;
    let mut last = false;
    loop {
        let before = prog.funcs.len();
        let (pending, unsolved) = round(prog, dg, &todo, first, last, probe.as_ref());
        if (!pending && unsolved.is_empty()) || dg.has_errors() {
            break;
        }
        // r742: instances of generic functions inferred from an expected `fn`
        // type (`apply(id, 4)`) are expanded now; the new bodies get their turn.
        crate::mono::expand_late(prog, dg);
        crate::dargs::apply_new(prog, dg, before);
        if !unsolved.is_empty() {
            if last {
                break;
            }
            // no instance and the same questions as before: more rounds do not help
            last = !first && !pending && unsolved == todo;
            probe = Some(ask_checker(prog));
        }
        todo = unsolved;
        todo.extend(before..prog.funcs.len());
        first = false;
        if todo.is_empty() {
            break;
        }
    }
}

/// Runs the type checker over the unfinished program and throws its messages away.
fn ask_checker(prog: &Program) -> Probe {
    let mut scratch = Diags::probe();
    crate::impls::log_begin();
    crate::fnval::log_results_begin();
    crate::gc::preserved(|| {
        let _ = crate::sema::check(prog, &mut scratch);
    });
    Probe {
        targets: crate::impls::log_take().into_iter().collect(),
        results: crate::fnval::log_results_take(),
        sources: crate::forloop::take_sources(),
    }
}

/// One walk over the functions `todo`. Yields whether new instances were recorded and the
/// functions with calls that need another round.
fn round(
    prog: &mut Program,
    dg: &mut Diags,
    todo: &[usize],
    first: bool,
    last_round: bool,
    probe: Option<&Probe>,
) -> (bool, Vec<usize>) {
    let mut sigs: crate::fntable::FnMap<Vec<TypeExpr>> = Default::default();
    let mut msigs: HashMap<String, Vec<Vec<TypeExpr>>> = HashMap::default();
    let mut methods: HashSet<String> = HashSet::default();
    for f in &prog.funcs {
        let tys: Vec<TypeExpr> = f.params.iter().map(|p| p.ty.clone()).collect();
        if f.params.first().map_or(false, |p| p.name == "self") {
            methods.insert(f.name.clone());
            if let Some(i) = f.name.rfind("__") {
                msigs.entry(f.name[i + 2..].to_string()).or_default().push(tys.clone());
            }
        }
        sigs.insert(f.name.clone(), tys);
    }
    let mut fields: HashMap<String, HashMap<String, TypeExpr>> = HashMap::default();
    for s in &prog.structs {
        fields.insert(s.name.clone(), s.fields.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect());
    }
    let rets: HashMap<String, TypeExpr> =
        prog.funcs.iter().filter_map(|f| f.ret.clone().map(|r| (f.name.clone(), r))).collect();
    let mut elems: HashMap<String, TypeExpr> = HashMap::default();
    for (name, inst) in crate::sema_generic::instantiations() {
        if !inst.is_fn && !inst.is_abstract && inst.base == "Vec" && inst.args.len() == 1 {
            elems.insert(name, inst.args[0].clone());
        }
    }
    let mut globals: HashMap<String, TypeExpr> = HashMap::default();
    for c in &prog.consts {
        globals.insert(c.name.clone(), c.ty.clone());
    }
    for s in &prog.statics {
        globals.insert(s.name.clone(), s.ty.clone());
    }
    let printers = crate::printany::wrappers(prog);
    let mut cx = Cx {
        sigs: &sigs,
        msigs: &msigs,
        fields: &fields,
        rets: &rets,
        elems: &elems,
        printers: &printers,
        globals: &globals,
        methods: &methods,
        scopes: Vec::new(),
        ret: None,
        inst_rets: HashMap::default(),
        pending: false,
        unsolved: false,
        last_round,
        strong_only: false,
        next: prog.expr_count,
        coll_res: HashMap::default(),
        coll_failed: HashSet::default(),
        new_elems: HashMap::default(),
        probe,
        dg,
    };
    let mut unsolved: Vec<usize> = Vec::new();
    for &i in todo {
        let f = &mut prog.funcs[i];
        cx.ret = f.ret.clone();
        cx.coll_res.clear();
        cx.coll_failed.clear();
        cx.scopes = vec![f.params.iter().map(|p| (p.name.clone(), Some(p.ty.clone()))).collect()];
        block(&mut cx, &mut f.body);
        if std::mem::take(&mut cx.unsolved) {
            unsolved.push(i);
        }
    }
    cx.ret = None;
    cx.scopes = vec![HashMap::default()];
    if first {
        for c in prog.consts.iter_mut() {
            let t = c.ty.clone();
            want(&mut cx, &mut c.value, Some(&t));
        }
        for s in prog.statics.iter_mut() {
            let t = s.ty.clone();
            want(&mut cx, &mut s.value, Some(&t));
        }
    }
    let pending = cx.pending;
    prog.expr_count = cx.next;
    (pending, unsolved)
}

fn block(cx: &mut Cx, b: &mut Block) {
    // r742: block scoping -- a `let` inside `{ .. }` ends with the block and a
    // shadowing `let` of another type does not leak into the outer one
    cx.scopes.push(HashMap::default());
    for s in b.stmts.iter_mut() {
        stmt(cx, s);
    }
    // r751: the hidden variables of untyped comprehensions get their inferred type
    for s in b.stmts.iter_mut() {
        if let Stmt::Let { name, ty, init, span, .. } = s {
            if !is_coll_marker(ty) {
                continue;
            }
            match cx.coll_res.get(name.as_str()).cloned() {
                Some((cty, nfn)) => {
                    *ty = Some(cty);
                    if let ExprKind::Call(n, _, _) = &mut init.kind {
                        *n = nfn;
                    }
                }
                None => {
                    if !cx.coll_failed.contains(name.as_str()) {
                        let sp = *span;
                        error_coll(cx, sp);
                    }
                }
            }
        }
    }
    cx.scopes.pop();
}

/// `x.map(f)` on a plain iterator goes through `IterPipe` (forloop/adapt.rs).
fn adapt(cx: &mut Cx, name: &str, args: &mut [Expr]) {
    let Some(method) = crate::impls::method_name(name) else { return };
    let Some(receiver) = args.first_mut().filter(|_| crate::forloop::is_adapter(method)) else { return };
    want(cx, receiver, None);
    let Some(TypeExpr::Named(owner, _)) = expr_ty(cx, receiver).map(strip) else { return };
    cx.pending |= crate::forloop::wrap(method, &owner, cx.rets, receiver, &mut cx.next);
}

/// `for x in value`: walk the source first, then let its type pick the loop.
fn over(cx: &mut Cx, s: &mut Stmt) {
    let Stmt::For { start, .. } = s else { return };
    want(cx, start, None);
    let source = match expr_ty(cx, start) {
        Some(t) => crate::forloop::Source::of(&strip(t)),
        None => cx.probe.and_then(|p| p.sources.get(&start.id).cloned()).unwrap_or(crate::forloop::Source::Unknown),
    };
    let facts = crate::forloop::Facts { source, returns: cx.rets, vecs: cx.elems, last: cx.last_round };
    if !crate::forloop::resolve(s, &facts, &mut cx.next) {
        cx.unsolved = true;
        return;
    }
    stmt(cx, s);
}

fn stmt(cx: &mut Cx, s: &mut Stmt) {
    if matches!(s, Stmt::For { name, .. } if crate::forloop::is_marker(name)) {
        return over(cx, s);
    }
    match s {
        Stmt::Let { name, ty, init, .. } if is_coll_marker(ty) => {
            // r751: the type arrives with the push inside the loops that follow
            let _ = init;
            declare(cx, name, None);
        }
        Stmt::Let { name, ty, init, .. } => {
            let t = ty.clone();
            want(cx, init, t.as_ref());
            let known = t.or_else(|| expr_ty(cx, init)).or_else(|| literal_default(cx, init));
            declare(cx, name, known);
        }
        Stmt::AssignOp { target, op, value, .. } => {
            want(cx, target, None);
            if matches!(op, BinOp::Add) && crate::fmtstr::is_builder(cx.rets, value) {
                crate::fmtstr::wrap(&mut cx.next, value);
            }
            want(cx, value, None);
        }
        Stmt::Assign { target, value, .. } => {
            // r740: `s.f = |x| ..` / `v[i] = gc |x| ..` / `f = |x| ..` -- the
            // expected type is the declared type of the target
            want(cx, target, None);
            let t = expr_ty(cx, target);
            want(cx, value, t.as_ref());
        }
        Stmt::Step { target, .. } => want(cx, target, None),
        Stmt::If { cond, then, els, .. } => {
            want(cx, cond, None);
            block(cx, then);
            if let Some(e) = els {
                stmt(cx, e);
            }
        }
        Stmt::While { cond, body, .. } => {
            want(cx, cond, None);
            block(cx, body);
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                let t = cx.ret.clone();
                want(cx, v, t.as_ref());
            }
        }
        Stmt::For { name, start, end, body, .. } => {
            want(cx, start, None);
            want(cx, end, None);
            cx.scopes.push(HashMap::default());
            // r751: the loop variable has the type of its range (a literal range is i32)
            let (s1, w1) = val_ty(cx, start);
            let (s2, w2) = val_ty(cx, end);
            let vt = s1.or(s2).or(w1).or(w2);
            declare(cx, name, vt);
            block(cx, body);
            cx.scopes.pop();
        }
        Stmt::Defer(inner, _, _) => stmt(cx, inner),
        Stmt::Expr(e) => want(cx, e, None),
        Stmt::Block(b) => block(cx, b),
        Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
    }
}

/// Visit `e`, knowing the type the context wants (if any).
fn want(cx: &mut Cx, e: &mut Expr, t: Option<&TypeExpr>) {
    if is_prelude_none(cx, e) {
        e.kind = ExprKind::Call("opt_none".to_string(), Vec::new(), e.span);
    }
    crate::fmtstr::coerce(cx.rets, &mut cx.next, e, t);
    if value_rewrite(cx, e, t) {
        return;
    }
    match &mut e.kind {
        ExprKind::Call(n, args, _) if n == crate::errors::TRY_NAME && args.len() == 1 => {
            // `try gc |x| ..`: the lambda is the operand
            // r750: `try x.m` -- bound method value
            match bound_method(cx, &args[0]) {
                Some(Some(lam)) => args[0] = lam,
                Some(None) => return,
                None => {}
            }
            want(cx, &mut args[0], t);
        }
        ExprKind::Lambda(d) => resolve(cx, d, t, e.span),
        _ => walk(cx, e, t),
    }
}

/// r742: a function NAME used as a value.
/// * `id` (generic fn, no type arguments) where a `fn(..)` type is expected:
///   the type arguments come from that type (`apply(id, 4)`, `let f: fn(i32) -> i32 = id`,
///   struct field, `return`) -> the identifier becomes the instance name.
/// * `Type.m` (method of a struct, no call) -> the plain function `Type__m`, whose
///   first parameter is the receiver pointer.
/// * r750: a BOUND receiver `try x.m` (x a pointer variable) -> `try gc |a..| x.m(a..)`.
/// Returns true when `e` was rewritten or reported.
fn value_rewrite(cx: &mut Cx, e: &mut Expr, t: Option<&TypeExpr>) -> bool {
    match &e.kind {
        ExprKind::Ident(n) => {
            let n = n.clone();
            if lookup(cx, &n).is_some() || cx.globals.contains_key(&n) {
                return false;
            }
            // `mod.f` is read as one identifier when `mod` is an imported module
            let base = match n.split_once('.') {
                Some((_, f)) if crate::sema_generic::is_generic_fn(f) => f.to_string(),
                _ => n.clone(),
            };
            if !crate::sema_generic::is_generic_fn(&base) {
                return false;
            }
            let want_t = match t {
                Some(t @ TypeExpr::Fn { .. }) => t.clone(),
                _ => return false,
            };
            match crate::sema_generic::infer_fn_value(&base, &want_t, e.span) {
                Ok(m) => {
                    e.kind = ExprKind::Ident(m);
                    cx.pending = true;
                }
                Err(msg) => cx.dg.error(e.span, msg),
            }
            true
        }
        ExprKind::Field(inner, m, _) => {
            let m = m.clone();
            if let ExprKind::Ident(s) = &inner.kind {
                // `Type.m`: `Type` is a struct, no variable
                if lookup(cx, s).is_none() && !cx.globals.contains_key(s) {
                    let f = format!("{}__{}", s, m);
                    if cx.fields.contains_key(s) && cx.methods.contains(&f) {
                        e.kind = ExprKind::Ident(f);
                        return true;
                    }
                }
            }
            // `x.m` without a call: a method, no field (r750: bound method value)
            let payload = match t {
                Some(TypeExpr::Named(n, _)) => crate::errors::pending_inner(n).map(|x| x.1),
                _ => None,
            };
            match bound_method(cx, e) {
                Some(Some(lam)) => {
                    if payload.is_some() {
                        *e = lam;
                        walk(cx, e, None);
                    } else {
                        cx.dg.error_note(
                            e.span,
                            format!("method '{}' used as a value without a call needs `try`", m),
                            "a bound method value allocates a closure record (type `AllocError!fn(..)`): write `try x.m`",
                        );
                    }
                    return true;
                }
                Some(None) => return true,
                None => {}
            }
            false
        }
        _ => false,
    }
}

fn error_infer(cx: &mut Cx, sp: Span) {
    cx.dg.error_note(
        sp,
        "cannot infer the types of this lambda here",
        "use it where a `fn(..) -> R` type is known (argument of a function, `let f: fn(..) = ..`, `return`, struct field) or write the types: `|x: i32| -> i32 x + 1`",
    );
}

fn first_return_value(b: &Block) -> Option<&Expr> {
    b.stmts.iter().find_map(|s| stmt_return_value(s))
}

fn stmt_return_value(s: &Stmt) -> Option<&Expr> {
    match s {
        Stmt::Return { value: Some(v), .. } => Some(v),
        Stmt::If { then, els, .. } => {
            first_return_value(then).or_else(|| els.as_deref().and_then(stmt_return_value))
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => first_return_value(body),
        Stmt::Block(b) => first_return_value(b),
        _ => None,
    }
}

fn is_void_call(cx: &Cx, e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Call(n, _, _) if cx.sigs.contains_key(n) && !cx.rets.contains_key(n))
}

/// The type of the result of `d` as (evident, literal default); `params` = the types of its
/// parameters, where known.
pub(crate) fn lambda_result(
    cx: &mut Cx,
    d: &LambdaDecl,
    params: &[Option<TypeExpr>],
) -> (Option<TypeExpr>, Option<TypeExpr>) {
    if is_marker_ret(&d.ret).is_none() {
        return (d.ret.clone(), None);
    }
    let Some(e) = result_expr(d) else { return (None, None) };
    let scope = d.params.iter().zip(params).map(|(p, t)| (p.name.clone(), t.clone())).collect();
    cx.scopes.push(scope);
    for s in &d.body.stmts {
        if let Stmt::Let { name, ty, init, .. } = s {
            let t = ty.clone().or_else(|| val_ty(cx, init).0);
            declare(cx, name, t);
        }
    }
    let found = if crate::fmtstr::is_builder(cx.rets, e) {
        (Some(TypeExpr::Named(crate::strtype::NAME.to_string(), e.span)), None)
    } else {
        val_ty(cx, e)
    };
    cx.scopes.pop();
    found
}

/// `None` = unknown, `Some(None)` = the lambda returns nothing.
fn body_result_ty(cx: &mut Cx, d: &LambdaDecl) -> Option<Option<TypeExpr>> {
    match result_expr(d) {
        None => Some(None),
        Some(e) if is_void_call(cx, e) => Some(None),
        Some(_) => {
            let params: Vec<Option<TypeExpr>> = d.params.iter().map(|p| Some(p.ty.clone())).collect();
            let (strong, weak) = lambda_result(cx, d, &params);
            strong.or(weak).map(Some)
        }
    }
}

/// `thread.spawn` of a closure or function without a result is `spawn_unit`, which
/// needs no type argument.
fn use_unit_variant(cx: &mut Cx, name: &mut String, args: &[Expr]) {
    let Some(unit) = crate::thread_closure::unit_variant(name).filter(|u| cx.sigs.contains_key(*u)) else { return };
    let returns_nothing = match args.first().map(|a| &a.kind) {
        Some(ExprKind::Lambda(d)) => matches!(body_result_ty(cx, d), Some(None)) || result_expr(d).is_some_and(|e| is_void_method(cx, e)),
        Some(ExprKind::Ident(n)) if cx.sigs.contains_key(n) => !cx.rets.contains_key(n),
        // anything else is refused by the type checker, which needs an instance for that
        other => other.is_some(),
    };
    if returns_nothing {
        *name = unit.to_string();
    }
}

fn is_void_method(cx: &Cx, e: &Expr) -> bool {
    let ExprKind::Call(name, args, _) = &e.kind else { return false };
    let Some(method) = crate::impls::method_name(name) else { return false };
    let Some(TypeExpr::Named(s, _)) = args.first().and_then(|r| expr_ty(cx, r)).map(strip) else { return false };
    let full = format!("{}__{}", s, method);
    cx.sigs.contains_key(&full) && !cx.rets.contains_key(&full)
}

fn infer_from_body(cx: &mut Cx, d: &mut LambdaDecl, sp: Span) {
    let untyped = d.params.iter().any(|p| is_infer(&p.ty));
    let marker = match is_marker_ret(&d.ret) {
        Some(m) if !untyped => m,
        _ => return error_infer(cx, sp),
    };
    let ret = match body_result_ty(cx, d) {
        Some(r) => r,
        None => return error_infer(cx, sp),
    };
    d.ret = ret.clone();
    if marker == RET_EXPR && ret.is_some() {
        if let Some(Stmt::Expr(ex)) = d.body.stmts.pop() {
            let esp = ex.span;
            d.body.stmts.push(Stmt::Return { value: Some(ex), span: esp });
        }
    }
}

fn resolve(cx: &mut Cx, d: &mut LambdaDecl, t: Option<&TypeExpr>, sp: Span) {
    // `E!fn(..)` (the result of `gc |..| ..`): the payload is the function type
    let payload: Option<TypeExpr> = match t {
        Some(TypeExpr::Named(n, _)) => crate::errors::pending_inner(n).map(|x| x.1),
        _ => None,
    };
    let t: Option<&TypeExpr> = payload.as_ref().or(t);
    if has_marker(d) {
        match t {
            Some(TypeExpr::Fn { params, ret, .. }) => {
                if params.len() != d.params.len() {
                    cx.dg.error_note(
                        sp,
                        format!("this lambda takes {} parameter(s) but the expected function type has {}", d.params.len(), params.len()),
                        "the number of `|..|` names must match the `fn(..)` type",
                    );
                } else {
                    for (p, w) in d.params.iter_mut().zip(params.iter()) {
                        if is_infer(&p.ty) {
                            p.ty = w.clone();
                            p.lent_pointer = true;
                        }
                    }
                    match is_marker_ret(&d.ret) {
                        Some(m) => {
                            d.ret = ret.as_ref().map(|r| (**r).clone());
                            if m == RET_EXPR && d.ret.is_some() {
                                // expression body -> `return <expr>`
                                if let Some(Stmt::Expr(_)) = d.body.stmts.last() {
                                    if let Some(Stmt::Expr(ex)) = d.body.stmts.pop() {
                                        let esp = ex.span;
                                        d.body.stmts.push(Stmt::Return { value: Some(ex), span: esp });
                                    }
                                }
                            }
                        }
                        None => {}
                    }
                }
            }
            _ => infer_from_body(cx, d, sp),
        }
    }
    walk_body(cx, d);
}

/// The body with the parameters in scope; its own `return` is checked against the lambda result.
fn walk_body(cx: &mut Cx, d: &mut LambdaDecl) {
    let saved = cx.ret.take();
    cx.ret = d.ret.clone();
    let ps: HashMap<String, Option<TypeExpr>> = d
        .params
        .iter()
        .map(|p| {
            let known = !is_infer(&p.ty);
            (p.name.clone(), if known { Some(p.ty.clone()) } else { None })
        })
        .collect();
    cx.scopes.push(ps);
    block(cx, &mut d.body);
    cx.scopes.pop();
    cx.ret = saved;
}

fn match_arms(cx: &mut Cx, name: &str) {
    use crate::sema_match::{match_index_of, put_match, take_match, MatchKind};
    let idx = match match_index_of(name) {
        Some(idx) => idx,
        None => return,
    };
    let mut info = match take_match(idx) {
        Some(info) => info,
        None => return,
    };
    let kind = info.kind;
    want(cx, &mut info.subject, None);
    for arm in info.arms.iter_mut() {
        let mut names = Vec::new();
        crate::moves::pattern_names(&arm.pat, &mut names);
        cx.scopes.push(HashMap::default());
        for n in &names {
            declare(cx, n, None);
        }
        block(cx, &mut arm.body);
        cx.scopes.pop();
        if kind != MatchKind::Stmt {
            if let Some(Stmt::Expr(tail)) = arm.body.stmts.last_mut() {
                crate::fmtstr::coerce_value(cx.rets, &mut cx.next, tail);
            }
        }
    }
    put_match(idx, info);
}

fn walk(cx: &mut Cx, e: &mut Expr, want_ty: Option<&TypeExpr>) {
    match &mut e.kind {
        ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Ident(_) => {}
        ExprKind::Unary(_, a) | ExprKind::Cast(a, _) | ExprKind::Field(a, _, _) => want(cx, a, None),
        ExprKind::Text(_, a) => want(cx, a, None),
        ExprKind::Named(_, a, _) => want(cx, a, None),
        ExprKind::Binary(op, a, b) => {
            crate::fmtstr::coerce_operands(cx.rets, &mut cx.next, *op, a, b);
            want(cx, a, None);
            want(cx, b, None);
        }
        ExprKind::Index(a, b) | ExprKind::ArrayRepeat(a, b) => {
            want(cx, a, None);
            want(cx, b, None);
        }
        ExprKind::IfElse(c, a, b) => {
            want(cx, c, None);
            want(cx, a, None);
            want(cx, b, None);
            crate::fmtstr::coerce_branches(cx.rets, &mut cx.next, a, b);
        }
        ExprKind::Syscall(xs) | ExprKind::ArrayLit(xs) => {
            for x in xs.iter_mut() {
                want(cx, x, None);
            }
        }
        ExprKind::StructLit(name, fs, nspan) if crate::sema_generic::is_generic_struct(name) => {
            infer_struct_lit(cx, name, fs, want_ty, *nspan);
        }
        ExprKind::StructLit(name, fs, _) => {
            let ftys = cx.fields.get(name.as_str());
            let tys: Vec<Option<TypeExpr>> =
                fs.iter().map(|(fname, _, _)| ftys.and_then(|m| m.get(fname)).cloned()).collect();
            for ((_, fe, _), t) in fs.iter_mut().zip(tys.iter()) {
                want(cx, fe, t.as_ref());
            }
        }
        ExprKind::Lambda(d) => {
            let sp = e.span;
            resolve(cx, d, None, sp);
        }
        ExprKind::Call(name, _, _) if crate::sema_match::match_index_of(name).is_some() => {
            let name = name.clone();
            match_arms(cx, &name);
        }
        ExprKind::Call(name, args, _) if name.starts_with(crate::collsugar::COLL_ADD) => {
            for a in args.iter_mut() {
                want(cx, a, None);
            }
            let sp = e.span;
            coll_push(cx, name, args, sp);
        }
        ExprKind::Call(name, args, _) => {
            // r742b: `apply_g(id, 4)` -- a generic callee with a generic fn as a value
            // argument: the type arguments come from the other arguments.
            let mut inferred: Option<Vec<TypeExpr>> = None;
            let fn_value_arg = args.iter().any(|a| generic_fn_value(cx, a).is_some());
            adapt(cx, name, args);
            // r1746: the receiver type of a generic method decides its signature
            let generic_method = generic_method::is_call(name);
            if generic_method {
                want(cx, &mut args[0], None);
                generic_method::bind_defaults(cx, name, args, e.span);
                visit_generic_args_first(cx, args, true);
            }
            if name == SOME_NAME && option_prelude_ready(cx, SOME_NAME) {
                *name = "opt_some".to_string();
            }
            if crate::sema_generic::is_generic_fn(name)
                && crate::impls::method_name(name).is_none()
                && lookup(cx, name).is_none()
            {
                use_unit_variant(cx, name, args);
                inferred = infer_bare_call(cx, name, args, want_ty, e.span, fn_value_arg);
            }
            let asked = std::mem::take(&mut cx.unsolved);
            if inferred.is_none() {
                let sp = e.span;
                inferred = generic_method::call(cx, name, args, want_ty, sp)
                    .or_else(|| generic_method::bare_call(cx, name, args, want_ty, sp));
            }
            let open = cx.unsolved;
            cx.unsolved |= asked;
            if inferred.is_none() {
                infer_enum_ctor(cx, e.id, e.span, name, args);
            }
            let target_sig = method_target_sig(cx, name, args).or_else(|| receiver_sig(cx, name, args));
            let tys: Option<Vec<TypeExpr>> = if inferred.is_some() { inferred } else if target_sig.is_some() { target_sig } else { match crate::impls::method_name(name) {
                Some(m) => cx.msigs.get(m).and_then(|v| {
                    if args.iter().any(|a| matches!(a.kind, ExprKind::Lambda(_))) {
                        crate::recheck::want_full("a closure typed by all methods of one name");
                    }
                    let c: Vec<&Vec<TypeExpr>> = v.iter().filter(|s| s.len() == args.len()).collect();
                    let first = c.first()?;
                    // all candidates must agree on every fn-typed position
                    for i in 0..args.len() {
                        let k = ty_key(&first[i]);
                        if c.iter().any(|s| ty_key(&s[i]) != k) {
                            let mut out: Vec<TypeExpr> = (*first).clone();
                            out[i] = TypeExpr::Named(INFER.to_string(), e.span);
                            return Some(out);
                        }
                    }
                    Some((*first).clone())
                }),
                None => cx.sigs.get(name.as_str()).cloned(),
            } };
            for (i, a) in args.iter_mut().enumerate().skip(generic_method as usize) {
                if let (true, false, ExprKind::Lambda(l)) = (open, cx.last_round, &mut a.kind) {
                    // The result type arrives with the next round. The type checker can only
                    // tell it once the generic calls inside the body have their instances.
                    if l.params.iter().all(|p| !is_infer(&p.ty)) {
                        walk_body(cx, l);
                    }
                    continue;
                }
                let t = tys.as_ref().and_then(|v| v.get(i)).filter(|_| i != 1 || !is_interpolation(name));
                want(cx, a, t);
            }
            if cx.printers.contains(name.as_str()) {
                crate::printany::wrap_argument(&mut cx.next, cx.rets, args);
            }
        }
    }
}

/// `f"{x}"` is `fmt_value(chain, x)` until the type check picks the step for the type of `x`; the
/// parameter type of the placeholder says nothing about `x`.
fn is_interpolation(name: &str) -> bool {
    crate::sema::fmt_value_head(name).or_else(|| crate::sema::fmt_spec_head(name)).is_some()
}

const SOME_NAME: &str = "Some";
const NONE_NAME: &str = "None";

fn option_prelude_ready(cx: &Cx, name: &str) -> bool {
    let ctor = if name == SOME_NAME { "opt_some" } else { "opt_none" };
    crate::sema_generic::is_generic_fn(ctor)
        && !cx.sigs.contains_key(name)
        && lookup(cx, name).is_none()
        && !cx.globals.contains_key(name)
}

fn is_prelude_none(cx: &Cx, e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Ident(n) if n == NONE_NAME) && option_prelude_ready(cx, NONE_NAME)
}

fn is_bare_generic_arg(a: &Expr) -> bool {
    matches!(&a.kind, ExprKind::Call(n, _, _) if crate::sema_generic::is_generic_fn(n) || n == SOME_NAME)
}

fn visit_generic_args_first(cx: &mut Cx, args: &mut [Expr], strong_only: bool) {
    let saved = std::mem::replace(&mut cx.strong_only, strong_only);
    for a in args.iter_mut().filter(|a| is_bare_generic_arg(a)) {
        want(cx, a, None);
    }
    cx.strong_only = saved;
}

/// The values are visited before and after: first they name the instance, then they get its
/// field types (struct_infer.rs).
fn infer_struct_lit(cx: &mut Cx, name: &mut String, fields: &mut [(String, Expr, Span)], want_ty: Option<&TypeExpr>, at: Span) {
    for (_, value, _) in fields.iter_mut().filter(|(_, v, _)| !matches!(v.kind, ExprKind::Lambda(_))) {
        want(cx, value, None);
    }
    let evidence: Vec<crate::struct_infer::FieldEvidence> = fields
        .iter()
        .map(|(field, value, _)| {
            let (strong, weak) = arg_ty(cx, value);
            (field.as_str(), strong, weak)
        })
        .collect();
    let Some(instance) = crate::struct_infer::infer(name, &evidence, want_ty, at) else {
        cx.unsolved |= !cx.last_round;
        return;
    };
    let types = crate::struct_infer::field_types(&instance);
    *name = instance;
    cx.pending = true;
    for (field, value, _) in fields.iter_mut() {
        want(cx, value, types.get(field));
    }
}

fn try_infer_call(
    cx: &Cx,
    name: &str,
    args: &[Expr],
    want_ty: Option<&TypeExpr>,
    at: Span,
) -> Result<(String, Vec<TypeExpr>, Option<TypeExpr>), String> {
    let tys: Vec<(Option<TypeExpr>, Option<TypeExpr>)> = args.iter().map(|a| arg_ty(cx, a)).collect();
    let strong: Vec<Option<TypeExpr>> = tys.iter().map(|t| t.0.clone()).collect();
    let weak: Vec<Option<TypeExpr>> = tys.iter().map(|t| t.1.clone()).collect();
    crate::sema_generic::infer_call(name, &strong, &weak, want_ty, !cx.strong_only, at)
}

fn infer_bare_call(
    cx: &mut Cx,
    name: &mut String,
    args: &mut [Expr],
    want_ty: Option<&TypeExpr>,
    at: Span,
    fn_value_arg: bool,
) -> Option<Vec<TypeExpr>> {
    visit_generic_args_first(cx, args, true);
    let mut result = try_infer_call(cx, name, args, want_ty, at);
    if result.is_err() && !cx.strong_only && args.iter().any(is_bare_generic_arg) {
        visit_generic_args_first(cx, args, false);
        result = try_infer_call(cx, name, args, want_ty, at);
    }
    match result {
        Ok((m, ptys, ret)) => {
            if let Some(r) = ret {
                cx.inst_rets.insert(m.clone(), r);
            }
            *name = m;
            cx.pending = true;
            Some(ptys)
        }
        Err(msg) if fn_value_arg => {
            cx.dg.error(at, msg);
            None
        }
        Err(_) => None,
    }
}

fn receiver_sig(cx: &Cx, name: &str, args: &[Expr]) -> Option<Vec<TypeExpr>> {
    let m = crate::impls::method_name(name)?;
    match strip(expr_ty(cx, args.first()?)?) {
        TypeExpr::Named(s, _) => cx.sigs.get(&format!("{}__{}", s, m)).cloned(),
        _ => None,
    }
}

fn method_target_sig(cx: &Cx, name: &str, args: &[Expr]) -> Option<Vec<TypeExpr>> {
    crate::impls::method_name(name)?;
    let receiver = args.first()?;
    cx.sigs.get(cx.probe?.targets.get(&receiver.id)?.as_str()).cloned()
}
