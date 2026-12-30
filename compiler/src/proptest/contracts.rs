// SPDX-License-Identifier: MPL-2.0
//! `--test-contracts`: which functions can be tested from their clauses alone,
//! and the function that says whether an input satisfies `requires`.

use std::collections::HashSet;

use crate::ast::{BinOp, Block, Expr, ExprKind, FnDecl, Program, Stmt, TypeExpr};
use crate::fx;

pub(super) fn has_clauses(f: &FnDecl) -> bool {
    let (requires, ensures) = crate::contracts::clauses_of(f);
    !requires.is_empty() || !ensures.is_empty()
}

/// Functions of the user's files with a clause, tests aside.
pub(super) fn candidates(prog: &Program, user_files: &HashSet<u32>) -> Vec<FnDecl> {
    prog.funcs
        .iter()
        .filter(|f| user_files.contains(&f.span.file) && !crate::testrun::is_test(f) && has_clauses(f))
        .cloned()
        .collect()
}

/// Templates with a clause: there is no type to generate for, but they must be named.
pub(super) fn generic_candidates(user_files: &HashSet<u32>) -> Vec<FnDecl> {
    let mut found: Vec<FnDecl> = user_files
        .iter()
        .flat_map(|file| crate::sema_generic::fn_templates_the_file(*file))
        .filter_map(|name| crate::sema_generic::fn_template(&name))
        .map(|t| t.decl)
        .chain(crate::sema_generic::generic_method_templates().into_iter().map(|t| t.decl))
        .filter(|f| user_files.contains(&f.span.file) && has_clauses(f))
        .collect();
    found.sort_by_key(|f| (f.span.file, f.span.line, f.span.col));
    found.dedup_by_key(|f| (f.span.file, f.span.line, f.span.col));
    found
}

/// Why `f` cannot be run on made up arguments; the types are checked by the caller.
pub(super) fn reason_to_skip(f: &FnDecl, pure: &fx::HashSet<String>) -> Option<&'static str> {
    if f.foreign().is_some() {
        return Some("is 'extern', its body is not here");
    }
    if f.params.iter().any(|p| p.refk == 0 && matches!(p.ty, TypeExpr::Ptr { reference: false, .. })) {
        return Some("takes a raw pointer");
    }
    if !pure.contains(&f.name) {
        return Some("is not pure (it may have effects a test must not repeat)");
    }
    None
}

/// Adds `<name>__prop_pre`, the `requires` of `f` as a `bool` function over the
/// same parameters, and returns its name. `None`: every input is fine.
pub(super) fn precondition(prog: &mut Program, f: &FnDecl) -> Option<String> {
    let (requires, _) = crate::contracts::clauses_of(f);
    let mut conditions = requires.into_iter().cloned();
    let first = conditions.next()?;
    let all = conditions.fold(first, |left, right| {
        let span = right.span;
        Expr { id: left.id, kind: ExprKind::Binary(BinOp::LAnd, Box::new(left), Box::new(right)), span }
    });
    // Whatever the parser put in front of the clauses (reference parameters) stays.
    let mut stmts: Vec<Stmt> =
        f.body.stmts.iter().take_while(|s| !crate::contracts::is_clause(s)).cloned().collect();
    stmts.push(Stmt::Return { value: Some(all), span: f.span });
    let mut body = Block { stmts, span: f.body.span, end: f.body.end };
    // the copied conditions need expression ids of their own
    crate::mono::renumber_block(&mut body, &mut prog.expr_count);
    let name = format!("{}__prop_pre", f.name);
    let pre = FnDecl {
        name: name.clone(),
        ret: Some(TypeExpr::Named("bool".to_string(), f.span)),
        body,
        attrs: Vec::new(),
        ..f.clone()
    };
    prog.funcs.push(pre);
    Some(name)
}
