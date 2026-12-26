// SPDX-License-Identifier: MPL-2.0
//! `async fn` / `.await` (r1563, r1474, docs/ASYNC.md).
//!
//! The parser reads `async fn f() -> T` as a function returning `Fut[T]` with
//! the marker attribute `__async`, and `x.await` as the field access `await`.

mod check;
pub(crate) mod lower;
pub(crate) mod split;

pub(crate) use check::{await_type, body_ret};

use crate::ast::*;
use crate::diag::Span;
use crate::lexer::TokKind;
use crate::parser::Parser;

pub const MARKER: &str = "__async";
pub(crate) const AWAIT: &str = "await";
/// What a user writes; a handle (`*mut`) to the cell below.
const HANDLE: &str = "Fut";
const CELL: &str = "FutCell";
const MAIN_BODY: &str = "__async_main";

pub(crate) fn is_async(f: &FnDecl) -> bool {
    f.attrs.iter().any(|a| a.name == MARKER)
}

pub(crate) fn marker(span: Span) -> Attr {
    Attr { name: MARKER.to_string(), args: Vec::new(), span }
}

/// The type `Fut[value]`.
pub(crate) fn handle_of(p: &mut Parser, value: TypeExpr, span: Span) -> TypeExpr {
    let cell = p.note_inst(CELL, vec![value], span, false);
    TypeExpr::Ptr { mutable: true, inner: Box::new(TypeExpr::Named(cell, span)), span, reference: false }
}

/// `parser.rs::parse_type_inner`: `Fut[T]` and `fut.Fut[T]`. A struct `Fut` of
/// the program itself wins.
pub(crate) fn hook_type(p: &mut Parser, name: &str, span: Span) -> Option<TypeExpr> {
    if crate::sema_generic::is_generic_struct(HANDLE) || !at_handle(p, name) {
        return None;
    }
    let mut args = p.generic_args()?;
    if args.len() != 1 {
        p.dg.error(span, format!("'Fut' takes 1 type argument, found {}", args.len()));
        return None;
    }
    args.pop().map(|value| handle_of(p, value, span))
}

/// Whether `name` (just read) starts `Fut[..]`; leaves the cursor at the `[`.
fn at_handle(p: &mut Parser, name: &str) -> bool {
    if name == HANDLE {
        return p.at(&TokKind::LBracket);
    }
    let qualified = p.modules.contains(name)
        && p.at(&TokKind::Dot)
        && matches!(p.toks.get(p.pos + 1).map(|t| &t.kind), Some(TokKind::Ident(m)) if m == HANDLE)
        && matches!(p.toks.get(p.pos + 2).map(|t| &t.kind), Some(TokKind::LBracket));
    if qualified {
        p.bump();
        p.bump();
    }
    qualified
}

/// The signature of an `async fn`: callers get `Fut[ret]`. `None` = refused.
pub(crate) fn signature(
    p: &mut Parser,
    name: &str,
    params: &[Param],
    ret: Option<TypeExpr>,
    span: Span,
) -> Option<TypeExpr> {
    if params.iter().any(|q| q.refk != 0) {
        p.dg.error(span, format!("async fn '{}': `&` and `inout` parameters are not supported", name));
        return None;
    }
    let value = match ret {
        Some(t) => t,
        None if name == "main" => TypeExpr::Named("i32".to_string(), span),
        None => {
            p.dg.error_help(span, format!("async fn '{}' needs a result type", name), "write `-> T` (use `-> bool` when there is nothing to return)");
            return None;
        }
    };
    Some(handle_of(p, value, span))
}

/// A method or generic `async fn` that was parsed like a plain one.
pub(crate) fn make_async(p: &mut Parser, mut d: FnDecl) -> Option<FnDecl> {
    d.ret = Some(signature(p, &d.name, &d.params, d.ret.take(), d.span)?);
    d.attrs.push(marker(d.span));
    Some(d)
}

/// End of a module: the rules about where `.await` may stand, and `async fn main`.
pub(crate) fn expand(prog: &mut Program, p: &mut Parser) {
    for f in &prog.funcs {
        check_closures(&f.body, p);
        if is_async(f) {
            check_defers(&f.body, p);
        } else {
            for sp in await_spans(&f.body) {
                p.dg.error_help(sp, "`.await` outside of an `async fn`", "mark the enclosing function `async fn`");
            }
        }
    }
    wrap_main(prog, p);
    prog.expr_count = p.next_id;
}

/// Every `.await` of `b` outside its closures.
fn await_spans(b: &Block) -> Vec<Span> {
    let mut out = Vec::new();
    crate::refparam::walk_exprs(b, &mut |e| {
        if let ExprKind::Field(_, name, sp) = &e.kind {
            if name == AWAIT {
                out.push(*sp);
            }
        }
    });
    out
}

/// A closure is a plain function of its own: it cannot wait.
fn check_closures(body: &Block, p: &mut Parser) {
    let mut inner = Vec::new();
    crate::refparam::walk_exprs(body, &mut |e| {
        if let ExprKind::Lambda(l) = &e.kind {
            inner.push(l.body.clone());
        }
    });
    for b in &inner {
        for sp in await_spans(b) {
            p.dg.error(sp, "`.await` inside a closure is not supported");
        }
        check_closures(b, p);
    }
}

/// A `defer` runs while a cancelled function is being left.
fn check_defers(body: &Block, p: &mut Parser) {
    for_each_defer(body, &mut |s| {
        for sp in await_spans(&Block { stmts: vec![s.clone()], span: s.span(), end: s.span() }) {
            p.dg.error(sp, "`.await` inside `defer` is not supported");
        }
    });
}

fn for_each_defer(b: &Block, f: &mut dyn FnMut(&Stmt)) {
    for s in &b.stmts {
        defer_in(s, f);
    }
}

fn defer_in(s: &Stmt, f: &mut dyn FnMut(&Stmt)) {
    match s {
        Stmt::Defer(inner, ..) => f(inner),
        Stmt::If { then, els, .. } => {
            for_each_defer(then, f);
            if let Some(e) = els {
                defer_in(e, f);
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => for_each_defer(body, f),
        Stmt::Block(b) => for_each_defer(b, f),
        _ => {}
    }
}

/// `async fn main` becomes the body of a plain `main` that runs the loop.
fn wrap_main(prog: &mut Program, p: &mut Parser) {
    let Some(at) = prog.funcs.iter().position(|f| f.name == "main" && is_async(f)) else { return };
    let span = prog.funcs[at].span;
    if !prog.funcs[at].params.is_empty() {
        p.dg.error(span, "'async fn main' takes no parameters");
        return;
    }
    let Some(fut) = prog.imports.iter().find(|i| i.path == ["async", "fut"]).map(|i| i.alias.clone()) else {
        p.dg.error_help(span, "'async fn main' needs the futures runtime", "add `import async.fut`");
        return;
    };
    let body = &mut prog.funcs[at];
    body.name = MAIN_BODY.to_string();
    if !matches!(body.body.stmts.last(), Some(Stmt::Return { .. })) {
        let zero = p.mk(span, ExprKind::Int(0));
        body.body.stmts.push(Stmt::Return { value: Some(zero), span });
    }
    let call = p.mk(span, ExprKind::Call(MAIN_BODY.to_string(), Vec::new(), span));
    let run = p.mk(span, ExprKind::Call(format!("{}.run_main", fut), vec![call], span));
    let ret = Stmt::Return { value: Some(run), span };
    let mut main = prog.funcs[at].clone();
    main.name = "main".to_string();
    main.attrs.retain(|a| a.name != MARKER);
    main.ret = Some(TypeExpr::Named("i32".to_string(), span));
    main.body = Block { stmts: vec![ret], span, end: span };
    prog.funcs.push(main);
}
