// SPDX-License-Identifier: MPL-2.0
//! Puts the user's statements and expressions where the generated source has
//! its placeholders, so that they keep their source positions.

use super::cfg::{Bind, Graph, State, Term};
use super::JUMP_PREFIX;
use crate::ast::*;
use crate::diag::Span;
use crate::fx::HashMap;

/// Whether the user code of a state names the local `name`.
pub(super) fn mentions(st: &State, name: &str) -> bool {
    let mut b = Block { stmts: st.stmts.clone(), span: Span::none(), end: Span::none() };
    let extra = match &st.term {
        Term::Await { expr, .. } | Term::Branch { cond: expr, .. } => Some(expr),
        _ => None,
    };
    let target = st.take.as_ref().and_then(|t| match &t.bind {
        Bind::Assign(e) => Some(e),
        _ => None,
    });
    b.stmts.extend(extra.into_iter().chain(target).map(|e| Stmt::Expr(e.clone())));
    let mut hit = false;
    crate::refparam::walk_exprs(&b, &mut |e| {
        // a call may go through a local holding a function value
        hit |= matches!(&e.kind, ExprKind::Ident(n) | ExprKind::Call(n, ..) if n == name);
    });
    hit
}

struct Tables {
    stmts: HashMap<String, Vec<Stmt>>,
    exprs: HashMap<String, Expr>,
}

fn tables(prog: &mut Program, graph: &mut Graph) -> Tables {
    let mut t = Tables { stmts: HashMap::default(), exprs: HashMap::default() };
    for (k, st) in graph.states.iter_mut().enumerate() {
        t.stmts.insert(format!("__splice_{}", k), std::mem::take(&mut st.stmts));
        if let Some(Bind::Assign(target)) = st.take.as_ref().map(|t| &t.bind) {
            let target = target.clone();
            let id = prog.expr_count;
            prog.expr_count += 1;
            let span = target.span;
            let value = Expr { id, span, kind: ExprKind::Ident("__bv".to_string()) };
            t.stmts.insert(format!("__splice_b{}", k), vec![Stmt::Assign { target, value, span }]);
        }
        match std::mem::replace(&mut st.term, Term::End) {
            Term::Await { expr, .. } | Term::Branch { cond: expr, .. } => {
                t.exprs.insert(format!("__x{}", k), expr);
            }
            _ => {}
        }
    }
    t
}

fn call_name(s: &Stmt) -> Option<&str> {
    match s {
        Stmt::Expr(Expr { kind: ExprKind::Call(n, args, _), .. }) if args.is_empty() => Some(n),
        _ => None,
    }
}

fn replace_jumps(s: &mut Stmt, bodies: &HashMap<String, Block>, jumps: &[String]) {
    if let Some(id) = call_name(s).and_then(|n| n.strip_prefix(JUMP_PREFIX)) {
        let body = id.parse::<usize>().ok().and_then(|i| jumps.get(i)).and_then(|n| bodies.get(n));
        if let Some(b) = body {
            *s = Stmt::Block(b.clone());
        }
        return;
    }
    match s {
        Stmt::If { then, els, .. } => {
            for x in &mut then.stmts {
                replace_jumps(x, bodies, jumps);
            }
            if let Some(e) = els {
                replace_jumps(e, bodies, jumps);
            }
        }
        Stmt::Block(b) => {
            for x in &mut b.stmts {
                replace_jumps(x, bodies, jumps);
            }
        }
        _ => {}
    }
}

/// Fills the placeholder `value` of a generated `let` or assignment.
fn fill(value: &mut Expr, exprs: &mut HashMap<String, Expr>) {
    if let ExprKind::Ident(n) = &value.kind {
        if let Some(user) = exprs.remove(n) {
            *value = user;
        }
    }
}

/// `jumps` names the generated functions whose body a `__jumpN()` marker
/// stands for; they are removed from `funcs`.
pub(super) fn apply(prog: &mut Program, funcs: &mut Vec<FnDecl>, graph: &mut Graph, jumps: &[String]) {
    let mut t = tables(prog, graph);
    let mut bodies: HashMap<String, Block> = HashMap::default();
    funcs.retain_mut(|f| {
        let is_jump = jumps.contains(&f.name);
        if is_jump {
            bodies.insert(f.name.clone(), f.body.clone());
        }
        !is_jump
    });
    for f in funcs.iter_mut() {
        for s in std::mem::take(&mut f.body.stmts) {
            if let Some(mut list) = call_name(&s).and_then(|key| t.stmts.remove(key)) {
                for x in &mut list {
                    replace_jumps(x, &bodies, jumps);
                }
                f.body.stmts.extend(list);
                continue;
            }
            let mut s = s;
            match &mut s {
                Stmt::Let { init, .. } => fill(init, &mut t.exprs),
                Stmt::Assign { value, .. } => fill(value, &mut t.exprs),
                _ => {}
            }
            f.body.stmts.push(s);
        }
    }
}
