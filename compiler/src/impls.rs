// SPDX-License-Identifier: MPL-2.0
//! `impl T { fn method(*mut self, …) }` — methods on struct types
//! (round 45).
//!
//! ## What happens here — and what explicitly does not
//!
//! A method is **no new kind of thing** in Firn. `impl` is a writing aid
//! with exactly two effects:
//!
//!  1. `impl T { fn m(*mut self, x: i32) … }` creates the ordinary function
//!     `T__m(self: *mut T, x: i32)` — nothing more. Afterwards it stands in
//!     `Program::funcs` like every other one and goes through the same type
//!     check, the same lowering, the same code generator.
//!  2. `x.m(a)` becomes the call of that function. Which function is meant
//!     is decided **by the static type of the receiver alone** — no vtable,
//!     no dynamic dispatch, no lookup at run time. Once the type is settled,
//!     the jump instruction is settled.
//!
//! Up to the type check the call carries the name `"method m"`. The space
//! makes it a name that can arise from no identifier of the source text —
//! the same build as `"gc C"` in `gc.rs`. `sema.rs` resolves it, and
//! `lower.rs` derives the very same resolution once more. Both compute from
//! the same material (receiver type + method name); a side table between
//! the phases deliberately does not exist, because it would have to be
//! dragged along in `firnc1` without being able to do anything that the
//! type does not say already.
//!
//! ## The receiver — why `*self` and not `&self`
//!
//! Firn has **no references**. It has pointers (`*T`, `*mut T`) and the
//! address operator `&x`. A `&self` would be a new term that appears
//! nowhere in the rest of the language. That is why the receiver is
//! written the way a parameter is written in Firn:
//!
//! ```text
//! impl Bytes {
//!     fn length(*self) -> usize        // self: *Bytes
//!     fn push(*mut self, v: u8)        // self: *mut Bytes
//!     fn head(self) -> u8              // self: Bytes   (copy)
//! }
//! ```
//!
//! At the call site **one** adaptation happens, namely the one you would
//! otherwise write by hand: if the method demands a pointer and the receiver
//! is present as a value, the compiler takes its address (`&x`). If it is
//! already present as a pointer, it is passed through. There is no more
//! automatism: no automatic dereferencing, no chain of `*`, no detours
//! through fields. Whoever wants a copy writes `(*p).m()`.
//!
//! That `*self` and `*mut self` admit the **same** receiver in the type
//! check is no sloppiness of this file but the rule of the language:
//! `sema::compatible` compares pointers without the mutability (`*T` and
//! `*mut T` can be used for each other). `*mut self` therefore says exactly
//! what `*mut T` says as a parameter type today — intent, not constraint.
//! Once that rule changes for parameters, it changes for the receiver
//! along with it by itself.
//!
//! ## Name resolution (SPEC addendum §12.6)
//!
//! * Methods and free functions live in **one** namespace, but under
//!   different names: the method `m` of `T` is called `T__m`. `m(x)`
//!   therefore never finds a method, and `x.m()` never finds a free
//!   function. Shadowing is thereby ruled out — there is nothing to shadow.
//! * In the module `str`, `T__m` becomes `str__T__m` while merging
//!   (`modules.rs`), and the type `T` becomes `str__T`. The resolution
//!   `struct name ++ "__" ++ method` still holds afterwards — it always
//!   computes with the name that the type carries at that point.
//! * Generic types (`Vec[T]`) have no methods during this round; see
//!   `docs/ROUND45.md`, section "deliberately left out".

use crate::ast::{Expr, ExprId, ExprKind, FnDecl, Param, Program, TypeExpr, UnOp};
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::fx::HashMap;

use crate::sema::{Checker, FnSig, TypeInfo};
use crate::sema_generic::TyParam;
use crate::types::{Type, TypeCtx};

/// Prefix of the method call not yet resolved in the AST.
/// The space makes it unreachable from the source text.
pub(crate) const P_CALL: &str = "method ";
/// r728: hidden method name of a call through an expression callee
/// (`v[i](x)`); the callee is the receiver.
pub(crate) const CALL_VALUE: &str = "__call";
/// r744: function behind `s[a:b:c]` on `str`/`Span` (module std.pystr).
pub(crate) const STEP_FLAGS_FN: &str = "pystr__slice_step_flags";
/// Separator in the name of the method function: `Type__method`.
pub(crate) const SEP: &str = "__";

/// Is this a method call that is not resolved yet? Yields the
/// method name.
pub(crate) fn method_name(name: &str) -> Option<&str> {
    name.strip_prefix(P_CALL)
}

thread_local! {
    /// r705: while `Some`, `hook_call` records `(receiver ExprId, resolved
    /// function)` for every method call it resolves (see `dargs::apply_late`).
    static RES_LOG: std::cell::RefCell<Option<Vec<(ExprId, String)>>> = std::cell::RefCell::new(None);
    /// r1734: the function being checked and every (user, used function) so far, for lazy_methods.rs
    static USES: std::cell::RefCell<(String, Vec<(String, String)>)> = Default::default();
}

/// The function whose body is being checked.
pub(crate) fn current_function() -> String {
    USES.with(|u| u.borrow().0.clone())
}

/// The type check of function `name` starts.
pub(crate) fn log_enter(name: &str) {
    USES.with(|u| u.borrow_mut().0 = name.to_string());
}

/// The function being checked uses `full` (call, method call or function value).
pub(crate) fn log_use(full: &str) {
    if RES_LOG.with(|l| l.borrow().is_none()) {
        return;
    }
    USES.with(|u| {
        let (user, uses) = &mut *u.borrow_mut();
        uses.push((user.clone(), full.to_string()));
    });
}

/// Stops recording and hands out the uses.
pub(crate) fn log_take_uses() -> Vec<(String, String)> {
    RES_LOG.with(|l| *l.borrow_mut() = None);
    USES.with(|u| std::mem::take(&mut u.borrow_mut().1))
}

/// Starts recording the method resolutions of the next type check.
pub(crate) fn log_begin() {
    RES_LOG.with(|l| *l.borrow_mut() = Some(Vec::new()));
    USES.with(|u| *u.borrow_mut() = Default::default());
}

/// Stops recording and hands out what was recorded.
pub(crate) fn log_take() -> Vec<(ExprId, String)> {
    RES_LOG.with(|l| l.borrow_mut().take().unwrap_or_default())
}

fn log_note(id: ExprId, full: &str) {
    log_use(full);
    RES_LOG.with(|l| {
        if let Some(v) = l.borrow_mut().as_mut() {
            v.push((id, full.to_string()));
        }
    });
}

/// Name of the function behind `Type.method`.
pub(crate) fn fn_name(ty: &str, method: &str) -> String {
    format!("{}{}{}", ty, SEP, method)
}

// ------------------------------------------------------------------- Parser

/// `// HOOK impl` in `parser.rs::program` — `impl T { … }` and (round
/// 46) `impl Interface for T { … }`.
///
/// `impl` is NO keyword (the tokenizer does not know it) but an identifier
/// in a position where nothing else may stand — the same solution as
/// `gc class` (gc.rs). That keeps `impl` valid as a variable name. `for`
/// on the other hand is a keyword already (the loop) and therefore
/// unambiguous here.
pub(crate) fn hook_item(p: &mut Parser, prog: &mut Program) -> bool {
    if !matches!(p.kind(), TokKind::Ident(n) if n == "impl") {
        return false;
    }
    if !matches!(p.toks.get(p.pos + 1).map(|t| &t.kind), Some(TokKind::Ident(_))) {
        return false;
    }
    match p.toks.get(p.pos + 2).map(|t| &t.kind) {
        Some(TokKind::LBrace) => {
            impl_decl(p, prog, false);
            true
        }
        Some(TokKind::LBracket) => {
            crate::impl_generic::hook_item(p)
        }
        Some(TokKind::KwFor) => {
            if !matches!(p.toks.get(p.pos + 3).map(|t| &t.kind), Some(TokKind::Ident(_))) {
                return false;
            }
            if matches!(p.toks.get(p.pos + 4).map(|t| &t.kind), Some(TokKind::LBracket)) {
                return crate::impl_generic::hook_item(p);
            }
            if !matches!(p.toks.get(p.pos + 4).map(|t| &t.kind), Some(TokKind::LBrace)) {
                return false;
            }
            impl_decl(p, prog, true);
            true
        }
        _ => false,
    }
}

fn impl_decl(p: &mut Parser, prog: &mut Program, is_for: bool) {
    let start = p.bump(); // 'impl'
    if !p.pending_attrs.is_empty() {
        let sp = p.pending_attrs[0].span;
        p.dg.error_note(
            sp,
            "no attribute is allowed before 'impl'".to_string(),
            "write the attribute before the individual method".to_string(),
        );
        p.pending_attrs.clear();
    }
    let (first, esp) = match p.ident("after 'impl'") {
        Some(x) => x,
        None => {
            p.recovering = false;
            p.sync_item();
            return;
        }
    };
    // HOOK iface: `impl Interface for T` (iface.rs, round 46). The block
    // creates THE SAME functions as `impl T` — the interface merely says
    // in addition what MUST stand in it.
    let (ty, tsp) = if is_for {
        p.bump(); // 'for'
        match p.ident("after 'for' in 'impl … for …'") {
            Some(x) => x,
            None => {
                p.recovering = false;
                p.sync_item();
                return;
            }
        }
    } else {
        (first.clone(), esp)
    };
    // ROUND 70: `impl Ord for int` is `impl Ord for i32`. The name is
    // folded here, at the ONE place where it enters the function name --
    // otherwise `int__less` and `i32__less` would both come into being and
    // a receiver of type i32 would find only one of the two.
    // HOOK alias: `impl Idx` with `type Idx = Point` is `impl Point` (alias.rs)
    let ty = match crate::alias::hook_impl_name(p, ty, tsp) {
        Some(t) => t,
        None => {
            // skip the whole block, or its methods would be read as items
            let mut depth = 0i32;
            while !p.at_eof() {
                if p.at(&TokKind::LBrace) {
                    depth += 1;
                } else if p.at(&TokKind::RBrace) {
                    depth -= 1;
                    if depth <= 0 {
                        p.bump();
                        break;
                    }
                }
                p.bump();
            }
            p.recovering = false;
            return;
        }
    };
    let ty = crate::types::canon_name(&ty).to_string();
    if is_for {
        crate::iface::remember_impl(first.clone(), ty.clone(), esp);
    }
    if !p.expect(TokKind::LBrace, "after the type name in 'impl'") {
        p.recovering = false;
        p.sync_item();
        return;
    }
    let mut defined: crate::fx::HashSet<String> = Default::default();
    crate::assoc::set_impl_ty(Some(&ty));
    loop {
        while p.eat(&TokKind::Semi) {}
        if p.at(&TokKind::RBrace) || p.at_eof() {
            break;
        }
        if p.dg.is_full() {
            break;
        }
        let before = p.pos;
        if crate::assoc::at_type_item(p) {
            if !crate::assoc::impl_item(p, &first, &ty, is_for) {
                crate::assoc::set_impl_ty(None);
                p.recovering = false;
                p.sync_item();
                return;
            }
            continue;
        }
        // Attributes of a method (attrs.rs); `fn_decl` takes them over.
        if p.at(&TokKind::Hash) {
            p.pending_attrs = p.attributes();
            continue;
        }
        if !p.at(&TokKind::KwFn) && !p.at_unsafe_fn() && !crate::privacy::at_priv(p) && !p.at_async_fn() {
            p.error_here(format!(
                "expected 'fn' in an impl block, found '{}'",
                p.kind().text()
            ));
            p.recovering = false;
            break;
        }
        // One broken method aborts the WHOLE block. Otherwise the actual
        // message is followed by a cascade of consequential errors, and the
        // first one — the only one that explains anything — drowns in it.
        match method(p, &ty, &ty, tsp, is_for) {
            Some((decl, own)) if !own.is_empty() => {
                defined.insert(decl.name.clone());
                crate::generic_method::register(p, &ty, Vec::new(), own, decl)
            }
            Some((decl, _)) => {
                defined.insert(decl.name.clone());
                prog.funcs.push(decl)
            }
            None => {
                p.recovering = false;
                p.sync_item();
                return;
            }
        }
        if p.pos == before {
            p.bump();
        }
    }
    crate::assoc::set_impl_ty(None);
    p.close(TokKind::RBrace, "at the end of the impl block");
    p.recovering = false;
    if is_for {
        crate::iface_default::add_defaults(p, prog, &first, &ty, &defined);
    }
    let _ = start;
}

/// One method: `fn name[U](<receiver>[, param…]) [-> T] { … }` and its own type
/// parameters (empty for an ordinary method).
/// `None` = aborted, the surrounding `impl` block is discarded.
pub(crate) fn method(
    p: &mut Parser,
    ty: &str,
    self_ty: &str,
    tsp: Span,
    is_for: bool,
) -> Option<(FnDecl, Vec<TyParam>)> {
    let private = crate::privacy::eat(p);
    let is_async = p.at_async_fn();
    if is_async {
        p.bump();
    }
    let is_unsafe = p.at_unsafe_fn();
    if is_unsafe {
        p.bump();
    }
    let start = p.bump(); // 'fn'
    if private {
        crate::privacy::declare(start);
    }
    let name = match p.ident("after 'fn' in an impl block") {
        Some((n, _)) => n,
        None => {
            p.recovering = false;
            p.sync_item();
            return None;
        }
    };
    if !p.at(&TokKind::LBracket) {
        return method_rest(p, ty, self_ty, tsp, is_for, name, start, is_unsafe)
            .and_then(|d| if is_async { crate::asyncfn::make_async(p, d) } else { Some(d) })
            .map(|d| (d, Vec::new()));
    }
    let own = p.generic_params()?;
    crate::sema_generic::enter_template();
    let decl = method_rest(p, ty, self_ty, tsp, is_for, name, start, is_unsafe);
    crate::sema_generic::leave_template();
    decl.and_then(|d| if is_async { crate::asyncfn::make_async(p, d) } else { Some(d) }).map(|d| (d, own))
}

fn method_rest(
    p: &mut Parser,
    ty: &str,
    self_ty: &str,
    tsp: Span,
    is_for: bool,
    name: String,
    start: Span,
    is_unsafe: bool,
) -> Option<FnDecl> {
    if !p.expect(TokKind::LParen, "after the method name") {
        p.recovering = false;
        p.sync_item();
        return None;
    }
    let mut params = Vec::new();
    let mut ref_params = Vec::new();
    if !starts_receiver(p) {
        p.allow_defaults = !is_for;
        let (all, refs) = p.params_ref();
        p.allow_defaults = false;
        params.extend(all);
        ref_params.extend(refs);
    } else {
        let slf = match self_param(p, self_ty, tsp) {
            Some(x) => x,
            None => {
                p.recovering = false;
                p.sync_item();
                return None;
            }
        };
        params.push(slf);
        ref_params = std::mem::take(&mut p.ref_params);
        if p.eat(&TokKind::Comma) {
            // r704: methods may have defaults, except in `impl I for T` (the
            // signature has to equal the interface).
            p.allow_defaults = !is_for;
            let (more, refs) = p.params_ref();
            p.allow_defaults = false;
            params.extend(more);
            ref_params.extend(refs);
        }
    }
    p.close(TokKind::RParen, "after the parameter list");
    p.recovering = false;
    let ret = if p.eat(&TokKind::Arrow) {
        match p.parse_type() {
            Some(t) => Some(t),
            None => {
                p.recovering = false;
                p.sync_item();
                return None;
            }
        }
    } else {
        None
    };
    let contracts = crate::contracts::parse::clauses(p);
    if !p.at_body() {
        p.error_here(format!(
            "expected '{{' at the start of the method body, found '{}'",
            p.kind().text()
        ));
        p.recovering = false;
        p.sync_item();
        return None;
    }
    let saved_ret = std::mem::replace(&mut p.cur_ret, ret.clone());
    let (mut body, body_at) = p.fn_body("at the start of the method body");
    if is_unsafe {
        crate::unsafety::mark(body.span);
    }
    p.cur_ret = saved_ret;
    p.recovering = false;
    crate::contracts::parse::attach(contracts, &mut body);
    p.finish_body(&ref_params, &mut body, ret.as_ref());
    let attrs = std::mem::take(&mut p.pending_attrs);
    Some(FnDecl {
        name: fn_name(ty, &name),
        params,
        ret,
        body,
        span: start,
        attrs,
        body_at,
        is_const: false,
    })
}

fn starts_receiver(p: &Parser) -> bool {
    receiver_at(&p.toks, p.pos)
}

/// Do the tokens from `pos` on spell a method receiver (`self`, `*self`, `inout self`, ..)?
pub(crate) fn receiver_at(toks: &[crate::lexer::Token], pos: usize) -> bool {
    let at = |i: usize| toks.get(pos + i).map(|t| &t.kind);
    let is_self = |k: Option<&TokKind>| matches!(k, Some(TokKind::Ident(n)) if n == "self");
    match at(0) {
        Some(TokKind::Ident(n)) if n == "self" => true,
        Some(TokKind::Ident(n)) if n == "inout" => is_self(at(1)),
        Some(TokKind::Amp) => is_self(at(1)),
        Some(TokKind::Star) => is_self(at(1)) || (matches!(at(1), Some(TokKind::KwMut)) && is_self(at(2))),
        _ => false,
    }
}

/// The receiver: `self`, `*self` or `*mut self`.
///
/// FOR A `gc class` (round 46) the receiver carries the INTERNAL struct
/// name `"gc K"`. That turns `*self` into exactly `Gc[K]` — a `gc class`
/// value exists on the heap only, a pointer to it is the only way to touch
/// it (SPEC §3.5.1). Whether `K` is a class is recorded in the registry of
/// `gc.rs`; it is filled while parsing, which is why `gc class K` has to
/// stand BEFORE the `impl` block (docs/ROUND46.md §9). The internal name
/// is not renamed by `modules.rs` — rightly so: class names hold
/// program wide.
fn self_param(p: &mut Parser, ty: &str, tsp: Span) -> Option<Param> {
    let class = crate::gc::is_class(ty);
    let tname = if class {
        format!("gc {}", ty)
    } else {
        ty.to_string()
    };
    if matches!(p.kind(), TokKind::Ident(n) if n == "self") {
        let sp = p.bump();
        if class {
            p.dg.error_note(
                sp,
                format!("'{}' is a gc class: the receiver cannot be a copy", ty),
                "a 'gc class' value lives only on the GC heap: write '*self' or '*mut self'"
                    .to_string(),
            );
            return None;
        }
        return Some(Param {
            name: "self".to_string(),
            ty: TypeExpr::Named(tname, tsp),
            span: sp,
            refk: 0,
            default: None,
            lent_pointer: false,
        });
    }
    if p.at(&TokKind::Star) {
        let star = p.span();
        if let Some((mutable, sp)) = ptr_self(p) {
            return Some(Param {
                name: "self".to_string(),
                ty: TypeExpr::Ptr {
                    mutable,
                    reference: false,
                    inner: Box::new(TypeExpr::Named(tname, tsp)),
                    span: Parser::join(star, sp),
                },
                span: sp,
                refk: 0,
                default: None,
                lent_pointer: true,
            });
        }
    }
    // ROUND REF3: `&self` (read-only) and `inout self` (modifiable) -- the
    // reference receivers. Like every reference parameter they lower to
    // `*T` / `*mut T`, and `self.f` dereferences automatically.
    let amp = p.at(&TokKind::Amp);
    let io = matches!(p.kind(), TokKind::Ident(n) if n == "inout");
    if (amp || io)
        && matches!(p.toks.get(p.pos + 1).map(|t| &t.kind), Some(TokKind::Ident(n)) if n == "self")
    {
        let start = p.span();
        p.bump(); // '&' or 'inout'
        let sp = p.bump(); // 'self'
        p.ref_params.push(crate::refparam::RefParam {
            name: "self".to_string(),
            inout: io,
            array: false,
            scalar: false,
        });
        return Some(Param {
            name: "self".to_string(),
            ty: TypeExpr::Ptr {
                mutable: io,
                reference: false,
                inner: Box::new(TypeExpr::Named(tname, tsp)),
                span: Parser::join(start, sp),
            },
            span: sp,
            refk: if io { 2 } else { 1 },
            default: None,
            lent_pointer: false,
        });
    }
    p.error_here(
        "the first parameter of a method is the receiver: 'self', '*self' or '*mut self' (or '&self', 'inout self')",
    );
    None
}

/// Consumes `*self` or `*mut self` and yields (mutable, position of
/// `self`). If no `self` follows, nothing is consumed.
pub(crate) fn ptr_self(p: &mut Parser) -> Option<(bool, Span)> {
    let with_mut = matches!(p.toks.get(p.pos + 1).map(|t| &t.kind), Some(TokKind::KwMut));
    let idx = if with_mut { p.pos + 2 } else { p.pos + 1 };
    if !matches!(p.toks.get(idx).map(|t| &t.kind), Some(TokKind::Ident(n)) if n == "self") {
        return None;
    }
    p.bump(); // '*'
    if with_mut {
        p.bump(); // 'mut'
    }
    Some((with_mut, p.bump())) // 'self'
}

/// `// HOOK impl` in `parser.rs::postfix` — `x.m(args)`.
///
/// The field name has already been read; if a bracket follows now, this is
/// a method call and not a field access. A qualified module access
/// (`module.function(..)`) never arrives here: `Parser::qualify` already
/// turned that into ONE name in `primary`.
pub(crate) fn hook_method_call(
    p: &mut Parser,
    base: &Expr,
    name: &str,
    nsp: Span,
) -> Option<Expr> {
    // The bracket has to stand on the SAME line. Without that question
    //     let g: usize = (*p).field
    //     (*p).field = 0
    // would be a method call `(*p).field((*p))` — the line break ends the
    // statement (SPEC §10), and exactly that is what `cont` checks.
    if !p.cont() || !p.at(&TokKind::LParen) {
        return None;
    }
    p.bump(); // '('
    let (args, end) = p.call_args("after the argument list of a method call");
    let mut all = Vec::with_capacity(args.len() + 1);
    all.push(base.clone());
    all.extend(args);
    let span = Parser::join(base.span, end);
    Some(p.mk(span, ExprKind::Call(format!("{}{}", P_CALL, name), all, nsp)))
}

// --------------------------------------------------------------- Type check

/// Structure behind a receiver type: `(index, already present as a pointer)`.
/// Only for the question "is that a `dyn I`?" — otherwise `receiver_prefix`.
fn receiver_structure(tcx: &TypeCtx, t: &Type) -> Option<(usize, bool)> {
    match t {
        Type::Struct(i) if tcx.structs.get(*i).is_some() => Some((*i, false)),
        Type::Ptr { inner, .. } => match &**inner {
            Type::Struct(i) if tcx.structs.get(*i).is_some() => Some((*i, true)),
            _ => None,
        },
        _ => None,
    }
}

/// The name under which the methods of this receiver stand, and whether it
/// is already present as a pointer: `(prefix, is_pointer)`.
///
/// Since round 50 that includes a BASE TYPE as well (`impl Ord for i32`
/// creates `i32__less`). An untyped integer literal explicitly does not
/// belong to it: `1.m()` would have no settled type, and nobody could say
/// which `impl` block was meant.
fn receiver_prefix(tcx: &TypeCtx, t: &Type) -> Option<(String, bool)> {
    fn name(tcx: &TypeCtx, t: &Type) -> Option<String> {
        match t {
            Type::Struct(i) if tcx.structs.get(*i).is_some() => {
                Some(crate::iface::method_prefix(tcx, *i))
            }
            other => crate::iface::base_ty_name(other).map(|s| s.to_string()),
        }
    }
    match t {
        Type::Ptr { inner, .. } => name(tcx, inner).map(|n| (n, true)),
        other => name(tcx, other).map(|n| (n, false)),
    }
}

/// Interface behind a receiver type, if it is a `dyn I`.
/// (Round 46; `sema::probe` asks here too.)
pub(crate) fn dyn_interface(tcx: &TypeCtx, t: &Type) -> Option<String> {
    let (i, _) = receiver_structure(tcx, t)?;
    let name = &tcx.structs.get(i)?.name;
    crate::iface::interface_of(name).map(|s| s.to_string())
}

/// Resolution: target function and whether the receiver is passed as an
/// ADDRESS. ONE place, three users — `sema::probe` (type hint),
/// `sema::call` (check) and `lower::lower_call` (call) all compute with
/// this, so that they cannot drift apart.
pub(crate) fn target_of(
    tcx: &TypeCtx,
    fns: &crate::fntable::FnTable,
    method: &str,
    recv: &Type,
) -> Option<(String, bool)> {
    let (prefixes, is_ptr) = receiver_prefixes(tcx, recv)?;
    let found = pick_method(fns, &prefixes, method, recv);
    // r744: the sugar `s[a:b:c]` on a `str`/`Span` is the library function
    // `pystr.slice_step_flags(s, a, b, c, flags)` (a new GC string)
    let full = match found {
        Some(f) => f,
        None if method == crate::parser::SLICE_STEP
            && crate::strtype::is_str_like(recv)
            && fns.contains_key(STEP_FLAGS_FN) =>
        {
            STEP_FLAGS_FN.to_string()
        }
        None => return None,
    };
    let sig = fns.get(&full)?;
    let will_ptr = sig.params.first().map(|t| t.is_ptr()).unwrap_or(false);
    Some((full, will_ptr && !is_ptr))
}

/// The function a checked call reaches, also through a method name.
pub(crate) fn call_target(
    tcx: &TypeCtx,
    fns: &crate::fntable::FnTable,
    tys: &[Type],
    name: &str,
    args: &[Expr],
) -> Option<String> {
    let Some(method) = method_name(name) else { return Some(name.to_string()) };
    let recv = tys.get(args.first()?.id as usize)?;
    target_of(tcx, fns, method, recv).map(|(full, _)| full)
}

/// The same for the lowering, which holds the finished `TypeInfo`.
pub(crate) fn target(info: &TypeInfo, method: &str, recv: &Type) -> Option<(String, bool)> {
    target_of(&info.tcx, &info.fns, method, recv)
}

/// **ROUND 68** — a FIELD of the receiver that holds a FUNCTION VALUE.
///
/// `c.hook(a, b)` is not a method call: `hook` is a field of `Ctx` whose
/// type is `fn(A, B) -> R` (round 58). Up to round 67 it had to be loaded
/// into a local first — `let h = c.hook; h(a, b)` (docs/ROUND63.md, gap 6).
///
/// The lookup runs **after** the method lookup, never before: a method of
/// the same name keeps winning, so no existing program changes its meaning.
/// Yields the structure index, the parameter types and the result type.
pub(crate) fn field_fn(
    tcx: &TypeCtx,
    recv: &Type,
    name: &str,
) -> Option<(usize, Vec<Type>, Type)> {
    let sidx = match recv {
        Type::Struct(i) => *i,
        // a pointer receiver, and with it `Gc[T]` — a gc class is a struct
        Type::Ptr { inner, .. } => match **inner {
            Type::Struct(i) => i,
            _ => return None,
        },
        _ => return None,
    };
    let f = tcx.structs.get(sidx)?.field(name)?;
    match &f.ty {
        Type::Fn { params, ret } => Some((sidx, params.clone(), (**ret).clone())),
        _ => None,
    }
}

pub(crate) fn is_slot(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(_) | ExprKind::Field(..) | ExprKind::Index(..) => true,
        ExprKind::Unary(op, _) => matches!(op, UnOp::Deref),
        _ => false,
    }
}

/// **ROUND 88** — every name under which the methods of this receiver may
/// stand, most specific FIRST, plus whether the receiver is already present
/// as a pointer.
///
/// For every ordinary type that is exactly one name, as before. Only the
/// builtin `str` gets a second chance: it is layout compatible with
/// `str.Span` (strtype.rs), and SPEC 8.1 promises the whole string library
/// on a `str` without a conversion function — so after its own name the
/// views follow, in the order in which they were declared.
///
/// THE ORDER IS THE COMPATIBILITY. `str` stays in front, so everything that
/// resolved up to round 87 resolves to exactly the same function today
/// (`a.length()` -> `str__length`, the free function of the module `str`).
/// Only what found NOTHING there — `part`, `ab`, `to`, `utf8_part` — now
/// reaches `impl Span`.
fn receiver_prefixes(tcx: &TypeCtx, t: &Type) -> Option<(Vec<String>, bool)> {
    let (name, is_ptr) = receiver_prefix(tcx, t)?;
    let mut out = vec![name];
    let bare = match t {
        Type::Ptr { inner, .. } => (**inner).clone(),
        other => other.clone(),
    };
    if crate::strtype::is_str_like(&bare) {
        if !crate::strtype::is_str(&bare) {
            out.push(crate::strtype::NAME.to_string());
        }
        for v in crate::strtype::view_names(tcx) {
            if !out.contains(&v) {
                out.push(v);
            }
        }
    }
    Some((out, is_ptr))
}

/// First function of the candidate prefixes that can take the receiver. On a
/// `str`, a function of the module `str` whose first parameter is a pointer
/// to another struct (`replace(out: *mut Bytes, ..)`) is not a method of the
/// string; the search goes on, and only when nothing fits does the first
/// existing name stay, so that the old messages do not change.
fn pick_method(
    fns: &crate::fntable::FnTable,
    prefixes: &[String],
    method: &str,
    recv: &Type,
) -> Option<String> {
    // r677: `x in v` asks the container
    if method == crate::membership::IN {
        let offered = crate::membership::CONTAINER_METHODS;
        return offered.iter().find_map(|m| pick_method(fns, prefixes, m, recv));
    }
    let existing: Vec<String> = prefixes
        .iter()
        .map(|p| fn_name(p, method))
        .filter(|f| fns.contains_key(f))
        .collect();
    let bare = match recv {
        Type::Ptr { inner, .. } => (**inner).clone(),
        other => other.clone(),
    };
    if crate::strtype::is_str_like(&bare) {
        if let Some(fit) = existing.iter().find(|f| fns.get(f).is_some_and(first_param_fits_str)) {
            return Some(fit.clone());
        }
    }
    existing.into_iter().next()
}

fn first_param_fits_str(sig: &FnSig) -> bool {
    match sig.params.first() {
        Some(Type::Ptr { inner, .. }) => match &**inner {
            Type::Struct(_) => crate::strtype::is_str_like(inner),
            _ => true,
        },
        _ => true,
    }
}

/// Edit distance (Levenshtein), two rows — the material for "did you mean".
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let c = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + c);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Length of the common beginning — a wrong `part` is closer to `parts_count`
/// than the pure edit distance says.
fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// **ROUND 88** — the note under "type 'T' has no method 'm'".
///
/// Up to round 87 this line printed EVERY name the type had. On a `str` that
/// was a list of over 200 entries in ONE line, and the one that was meant
/// (`Span__part`) stood in the middle of it. Now the five CLOSEST names come
/// first and the rest is counted: sorted by edit distance, ties broken by
/// the longer common beginning and then alphabetically, so the order is
/// settled and the message is reproducible.
fn nearest_note(sname: &str, method: &str, mut present: Vec<String>) -> String {
    if present.is_empty() {
        return format!("no 'impl' block is declared for '{}'", sname);
    }
    let total = present.len();
    present.sort_by(|a, b| {
        distance(method, a)
            .cmp(&distance(method, b))
            .then(common_prefix(method, b).cmp(&common_prefix(method, a)))
            .then(a.cmp(b))
    });
    if total <= 5 {
        return format!("'{}' has: {}", sname, present.join(", "));
    }
    format!("'{}' has: {} … and {} more", sname, present[..5].join(", "), total - 5)
}

/// All methods of a type, alphabetically — for the error message.
fn methods_of(ck: &Checker, prefix: &str) -> Vec<String> {
    let prefix = format!("{}{}", prefix, SEP);
    let mut names = ck.fns.names();
    names.extend(crate::lazy_methods::removed());
    let mut out: Vec<String> = names
        .iter()
        .filter_map(|k| k.strip_prefix(&prefix).map(|s| s.to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// `// HOOK impl` in `sema::Checker::call` — resolves `x.m(args)`.
pub(crate) fn hook_call(
    ck: &mut Checker,
    name: &str,
    args: &[Expr],
    nspan: Span,
    espan: Span,
) -> Option<Type> {
    let method = method_name(name)?.to_string();
    // The parser always puts the receiver down as the first argument.
    let recv = match args.first() {
        Some(e) => e,
        None => return Some(Type::Error),
    };
    let et = ck.expr(recv, None);
    if et.is_error() {
        for a in &args[1..] {
            ck.type_out_expr(a);
        }
        return Some(Type::Error);
    }
    // HOOK callidx (r728): `E(args)` -- E is an expression of function type.
    if method == CALL_VALUE {
        if let Type::Fn { params, ret } = &et {
            let shown = ck.tcx.name_of(&et);
            let found = args.len() - 1;
            if found != params.len() {
                ck.dg.error(
                    espan,
                    format!(
                        "the function value of type {} expects {} argument(s), found {}",
                        shown,
                        params.len(),
                        found
                    ),
                );
            }
            for (i, a) in args[1..].iter().enumerate() {
                match params.get(i) {
                    Some(p) => ck.check_argument("(callee)", i + 1, a, p),
                    None => ck.type_out_expr(a),
                }
            }
            return Some((**ret).clone());
        }
        for a in &args[1..] {
            ck.type_out_expr(a);
        }
        ck.dg.error(nspan, format!("a value of type {} cannot be called", ck.tcx.name_of(&et)));
        return Some(Type::Error);
    }
    // HOOK membership (r677): `len` / `in` on a fixed array
    if let Some(t) = crate::membership::check_array(ck, name, &et, args, nspan) {
        return Some(t);
    }
    // HOOK vslice (r728): `v[a:b]` on a `Vec[T]` -- a view, see foreach.rs.
    if crate::foreach::is_vec_slice(&ck.tcx, &ck.fns, name, &et, args.len()) {
        return Some(crate::foreach::check_vec_slice(ck, et, args));
    }
    // HOOK vsugar (r738): `v[a:b:c]`, `v.copy()`, `v[a:b] = w` on a `Vec[T]`
    if let Some(k) = crate::foreach::vec_sugar(&ck.tcx, &ck.fns, name, &et, args.len()) {
        return Some(crate::foreach::check_vec_sugar(ck, k, et, args));
    }
    // r738: a step slice / slice assignment on `str`/`Span` -- say what to use instead
    if let Some(m) = method_name(name) {
        if (m == crate::parser::SLICE_STEP || m == crate::parser::SLICE_ASSIGN)
            && crate::foreach::seq_struct(&ck.tcx, &et)
                .map(|i| crate::strtype::is_str_like(&Type::Struct(i)))
                .unwrap_or(false)
            && target_of(&ck.tcx, &ck.fns, m, &et).is_none()
        {
            for a in &args[1..] {
                ck.type_out_expr(a);
            }
            let msg = if m == crate::parser::SLICE_STEP {
                "a step slice 's[a:b:c]' of a string needs 'import std.pystr' (it calls pystr.slice_step_flags)"
            } else {
                "a string is immutable: 's[a:b] = e' is only defined for Vec"
            };
            ck.dg.error(nspan, msg.to_string());
            return Some(Type::Error);
        }
    }
    let (prefixes, is_ptr) = match receiver_prefixes(&ck.tcx, &et) {
        Some(x) => x,
        None => {
            for a in &args[1..] {
                ck.type_out_expr(a);
            }
            if let Some(message) = crate::membership::not_a_container(&method, &ck.tcx.name_of(&et)) {
                ck.dg.error(nspan, message);
                return Some(Type::Error);
            }
            ck.dg.error_note(
                nspan,
                format!(
                    "method '{}' on a value of type {} — this type cannot have methods",
                    method,
                    ck.tcx.name_of(&et)
                ),
                "a method is declared with 'impl Type { fn … }' for a struct or primitive type"
                    .to_string(),
            );
            return Some(Type::Error);
        }
    };
    // HOOK iface: `f.m(args)` on a `dyn I` — DYNAMIC DISPATCH. Which function
    // runs is settled at run time in the method table; the check is made
    // against the interface (iface.rs, round 46).
    if let Some((sidx, _)) = receiver_structure(&ck.tcx, &et) {
        let sname = ck.tcx.structs[sidx].name.clone();
        if let Some(iname) = crate::iface::interface_of(&sname) {
            let iname = iname.to_string();
            return Some(crate::iface::hook_method(
                ck, &iname, &method, args, &et, is_ptr, nspan, espan,
            ));
        }
    }
    // The name the RECEIVER carries — that is what the message talks about,
    // even when the function is found under `str__Span__…`.
    let prefix = prefixes[0].clone();
    let sname = prefix.clone();
    let mut hit = pick_method(&ck.fns, &prefixes, &method, &et);
    // r744: `s[a:b:c]` on a str/Span -> `pystr.slice_step_flags` (see `target_of`)
    if hit.is_none()
        && method == crate::parser::SLICE_STEP
        && crate::strtype::is_str_like(&et)
        && ck.fns.contains_key(STEP_FLAGS_FN)
    {
        hit = Some(STEP_FLAGS_FN.to_string());
    }
    let full = hit.clone().unwrap_or_else(|| fn_name(&prefix, &method));
    if crate::unsafety::is_unsafe_fn(&full) {
        ck.require_unsafe(espan, crate::unsafety::CALL_SITE);
    }
    crate::deprecation::note_use(ck.dg, &full, espan);
    let sig = match hit.and_then(|f| ck.fns.get(&f)) {
        Some(s) => s.clone(),
        None => {
            // HOOK fnval (ROUND 68): no method of that name — but perhaps a
            // FIELD holding a function value. `c.hook(a, b)` then calls
            // through that value; the receiver is only the place the value
            // is read from and is NOT passed on.
            if let Some((_, params, ret)) = field_fn(&ck.tcx, &et, &method) {
                let display = format!("{}.{}", prefix, method);
                let shown = ck.tcx.name_of(&Type::Fn {
                    params: params.clone(),
                    ret: Box::new(ret.clone()),
                });
                let found = args.len().saturating_sub(1);
                if found != params.len() {
                    ck.dg.error(
                        espan,
                        format!(
                            "the function value '{}' of type {} expects {} argument(s), found {}",
                            display,
                            shown,
                            params.len(),
                            found
                        ),
                    );
                }
                for (i, a) in args[1..].iter().enumerate() {
                    match params.get(i) {
                        Some(p) => ck.check_argument(&display, i + 1, a, p),
                        None => ck.type_out_expr(a),
                    }
                }
                return Some(ret);
            }
            if crate::generic_method::is_call(name) {
                log_note(recv.id, &full);
            }
            for a in &args[1..] {
                ck.type_out_expr(a);
            }
            let mut present: Vec<String> = Vec::new();
            for p in &prefixes {
                for m in methods_of(ck, p) {
                    if !present.contains(&m) {
                        present.push(m);
                    }
                }
            }
            // ROUND 88: does the name exist, only on a DIFFERENT type of the
            // same module? Then say THAT instead of claiming it does not
            // exist. On a `str` that is exactly the honest answer for
            // everything that WRITES: `str` is a view of octets that nobody
            // may change any more (SPEC 8.0), the buffer that can be written
            // to is `Bytes`.
            let tail = format!("{}{}", SEP, method);
            let elsewhere = present.iter().find(|n| n.ends_with(&tail)).cloned();
            if let Some(other) = elsewhere {
                let owner = other[..other.len() - tail.len()].to_string();
                ck.dg.error_note(
                    nspan,
                    format!("type '{}' has no method '{}'", sname, method),
                    format!(
                        "'{}' has it — '{}' does not, and cannot: it is a view of \
                         octets that nobody may change any more (SPEC 8.0). Build \
                         the text in a '{}' and hand out its view",
                        owner, sname, owner
                    ),
                );
                return Some(Type::Error);
            }
            if let Some(message) = crate::membership::not_a_container(&method, &sname) {
                ck.dg.error(nspan, message);
                return Some(Type::Error);
            }
            ck.dg.error_note(
                nspan,
                format!("type '{}' has no method '{}'", sname, method),
                nearest_note(&sname, &method, present),
            );
            return Some(Type::Error);
        }
    };
    let display = format!("{}.{}", prefix, method);
    log_note(recv.id, &full);
    crate::privacy::check_method(ck.dg, &full, &display, nspan);
    // Adapt the receiver — the only automatism at the call site.
    match sig.params.first() {
        Some(t) if !t.is_ptr() && is_ptr => {
            ck.dg.error_note(
                recv.span,
                format!(
                    "'{}' expects the receiver as a value, found {}",
                    display,
                    ck.tcx.name_of(&et)
                ),
                format!("write (*x).{}(…) if the copy is meant", method),
            );
        }
        _ => {}
    }
    crate::mutrecv::check(ck, recv, &et, &sig, &display);
    // The remaining arguments — counted WITHOUT the receiver.
    let expected = sig.params.len().saturating_sub(1);
    let found = args.len().saturating_sub(1);
    if found != expected {
        ck.dg.error(
            espan,
            format!(
                "method '{}' expects {} argument(s), found {}",
                display, expected, found
            ),
        );
    }
    crate::thread_closure::note_call(ck, &full, &args[1..]);
    for (i, a) in args[1..].iter().enumerate() {
        match sig.params.get(i + 1) {
            Some(p) => ck.check_argument(&display, i + 1, a, p),
            None => ck.type_out_expr(a),
        }
    }
    if matches!(sig.params.first(), Some(Type::Ptr { mutable: true, .. })) && !is_ptr {
        crate::capture::check_receiver(ck, recv);
    }
    ck.require_unsafe_lent_params(&full, args);
    Some(sig.ret)
}
