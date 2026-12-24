// SPDX-License-Identifier: MPL-2.0
//! `async fn` / `.await` lowering (r1563, docs/ASYNC.md).
//!
//! The parser reads `async fn` as an ordinary function carrying the marker
//! attribute `__async`, and `x.await` as the field access `await`. At the end
//! of a module this pass cuts every async body into states (`cfg`), writes the
//! state machine as Firn source (`gen`) and moves the user's statements into
//! it as syntax trees (`splice`).

mod cfg;
mod gen;
mod hoist;
mod sigs;
mod splice;

use crate::ast::*;
use crate::diag::{Diags, Span};
use sigs::Sigs;

pub const MARKER: &str = "__async";
const AWAIT: &str = "await";
const JUMP_PREFIX: &str = "__jump";

fn ty_text(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Named(n, _) => n.clone(),
        TypeExpr::Ptr { mutable, inner, .. } => {
            format!("*{}{}", if *mutable { "mut " } else { "" }, ty_text(inner))
        }
        TypeExpr::Array { elem, len, .. } => format!("[{}; {}]", ty_text(elem), len),
        TypeExpr::Fn { params, ret, .. } => {
            let ps: Vec<String> = params.iter().map(ty_text).collect();
            match ret {
                Some(r) => format!("fn({}) -> {}", ps.join(", "), ty_text(r)),
                None => format!("fn({})", ps.join(", ")),
            }
        }
        TypeExpr::Tuple(items, _) => {
            let ps: Vec<String> = items.iter().map(ty_text).collect();
            format!("({})", ps.join(", "))
        }
    }
}

fn await_inner(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Field(inner, name, _) if name == AWAIT => Some(inner),
        _ => None,
    }
}

fn await_spans_in_block(b: &Block) -> Vec<Span> {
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

fn await_spans(s: &Stmt) -> Vec<Span> {
    await_spans_in_block(&Block { stmts: vec![s.clone()], span: s.span(), end: s.span() })
}

fn is_async(f: &FnDecl) -> bool {
    f.attrs.iter().any(|a| a.name == MARKER)
}

fn lower_one(prog: &mut Program, mut f: FnDecl, sigs: &Sigs, dg: &mut Diags) {
    let span = f.span;
    let Some(ret) = f.ret.clone() else {
        dg.error_help(span, format!("async fn '{}' needs a result type", f.name), "write `-> T` (use `-> bool` when there is nothing to return)");
        return;
    };
    if f.params.iter().any(|p| p.refk != 0 || p.default.is_some()) {
        dg.error(span, format!("async fn '{}': `&`, `inout` and default parameters are not supported", f.name));
        return;
    }
    let builder = cfg::Builder::new(sigs, &ret, hoist::Hoist::new(prog.expr_count), dg);
    let (graph, next_id) = builder.build(&f.params, std::mem::take(&mut f.body.stmts));
    prog.expr_count = next_id;
    let Some(mut graph) = graph else { return };
    let framed = cfg::framed(&graph, splice::mentions);
    let Some(fields) = cfg::frame_fields(&graph, &framed, &f.name, dg) else { return };
    let machine = gen::Machine { name: &f.name, ret: ty_text(&ret), graph: &graph, framed: &framed, fields: &fields };
    let mut text = String::new();
    for imp in &prog.imports {
        text.push_str(&format!("import {}\n", imp.path.join(".")));
    }
    text.push_str(&machine.source(&f.params));
    let jumps: Vec<String> = (0..graph.jumps.len()).map(|id| machine.jump_fn(id)).collect();
    let name = format!("<async {}>", f.name);
    let file = dg.add_file(&name, &text);
    crate::dwarf::add_file(&name);
    // The frame code is the compiler's; the program's statements spliced into
    // it keep their own positions and stay checked.
    crate::unsafety::mark_generated_file(file);
    let toks = crate::lexer::lex_file(&text, file, dg);
    let mut gen = crate::parser::parse_module(&toks, dg, file, prog.expr_count);
    prog.expr_count = gen.expr_count;
    splice::apply(prog, &mut gen.funcs, &mut graph, &jumps);
    if let Some(entry) = gen.funcs.iter_mut().find(|g| g.name == f.name) {
        entry.attrs = f.attrs.iter().filter(|a| a.name != MARKER).cloned().collect();
        entry.span = span;
    }
    prog.funcs.extend(gen.funcs);
    prog.structs.extend(gen.structs);
}

pub fn expand(prog: &mut Program, dg: &mut Diags) {
    let mut misuse: Vec<Span> = Vec::new();
    for f in prog.funcs.iter().filter(|f| !is_async(f)) {
        misuse.extend(await_spans_in_block(&f.body));
    }
    for sp in misuse {
        dg.error_help(sp, "`.await` outside of an `async fn`", "mark the enclosing function `async fn`");
    }
    if !prog.funcs.iter().any(is_async) {
        return;
    }
    let sigs = Sigs::new(&prog.funcs);
    let (asyncs, rest): (Vec<FnDecl>, Vec<FnDecl>) = std::mem::take(&mut prog.funcs).into_iter().partition(is_async);
    prog.funcs = rest;
    for f in asyncs {
        lower_one(prog, f, &sigs, dg);
    }
}
