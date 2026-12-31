// SPDX-License-Identifier: MPL-2.0
//! `needs` / `assumes`: which outside resources a function touches
//! (docs/EFFECTS.md, docs/design/effects.md).
//!
//! `prepare` (before the type check) takes the clauses off the functions.
//! `check` (after lowering) computes the real sets over the call graph of the
//! raw FIR and refuses a function that declares too little. A program without
//! a `needs` clause is not analysed at all.

mod origin;
pub(crate) mod parse;
mod report;
mod require;
pub(crate) mod set;
mod solve;
mod syscall_table;

use std::cell::RefCell;

use crate::ast::{Expr, ExprKind, FnDecl, Program, Stmt};
use crate::diag::{Diags, Span};
use crate::fir::{Loc, Module};
use crate::fx::{HashMap, HashSet};
use set::Set;

pub(crate) use require::{exported, require, set_own_files};

/// A `needs` (checked) or `assumes` (trusted) clause of one function.
#[derive(Clone, Copy)]
pub(crate) struct Clause {
    pub trusted: bool,
    pub set: Set,
    pub span: Span,
}

#[derive(Default)]
struct State {
    clauses: HashMap<String, Clause>,
    /// Where the lowering emitted a `dyn` call, to name it in messages.
    dyn_calls: HashSet<(u32, u32, u32)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static WATCHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Is there anything to analyse in this program?
pub(crate) fn are_used() -> bool {
    // `assumes` alone must not count: std carries it, so every program would be analysed.
    // `--require-needs` counts: a partial check leaves bodies, and with them clauses, out.
    require::is_required() || STATE.with(|s| s.borrow().clauses.values().any(|c| !c.trusted))
}

/// Has this function to be lowered even if nothing calls it?
pub(crate) fn is_root(name: &str) -> bool {
    STATE.with(|s| s.borrow().clauses.get(name).is_some_and(|c| !c.trusted))
}

impl State {
    /// The clause of a symbol. `requires`/`ensures` split a function into
    /// entries with these suffixes; the clause stays theirs.
    fn clause(&self, symbol: &str) -> Option<&Clause> {
        let split = || symbol.strip_suffix("__impl").or_else(|| symbol.strip_suffix("__post"));
        self.clauses.get(symbol).or_else(|| split().and_then(|whole| self.clauses.get(whole)))
    }
}

/// Strips the parser's markers off all functions and remembers the clauses.
pub(crate) fn prepare(prog: &mut Program, dg: &mut Diags) {
    let mut clauses = HashMap::default();
    for f in prog.funcs.iter_mut() {
        if let Some(c) = take_clause(f, dg) {
            clauses.insert(f.name.clone(), c);
        }
    }
    STATE.with(|s| *s.borrow_mut() = State { clauses, dyn_calls: HashSet::default() });
    if are_used() {
        crate::recheck::want_full("effect sets need the bodies of all functions");
    }
}

fn take_clause(f: &mut FnDecl, dg: &mut Diags) -> Option<Clause> {
    let mut found: Option<Clause> = None;
    f.body.stmts.retain(|s| {
        let Some(c) = clause_of(s) else { return true };
        if found.is_some() {
            dg.error(c.span, "a function takes one 'needs' or 'assumes' clause");
        }
        found = Some(c);
        false
    });
    if let Some(c) = found {
        if f.foreign().is_some() && !c.trusted {
            dg.error(c.span, "'extern fn' has no body to check: write 'assumes' instead of 'needs'");
        }
    }
    found
}

fn clause_of(s: &Stmt) -> Option<Clause> {
    let Stmt::Expr(Expr { kind: ExprKind::Call(name, args, span), .. }) = s else { return None };
    let trusted = match name.as_str() {
        parse::NEEDS => false,
        parse::ASSUMES => true,
        _ => return None,
    };
    let ExprKind::Int(bits) = args.first()?.kind else { return None };
    Some(Clause { trusted, set: Set::from_bits(bits as u16), span: *span })
}

/// Called by the lowering for every call through a method table.
pub(crate) fn note_dyn_call(at: Loc) {
    STATE.with(|s| s.borrow_mut().dyn_calls.insert((at.file, at.line, at.col)));
}

/// The test functions of a `--test` build, for `watched_are_pure`.
pub(crate) fn watch_tests(functions: Vec<String>) {
    WATCHED.with(|w| *w.borrow_mut() = functions);
}

/// Does none of the watched functions reach anything outside but the console?
/// A name the module does not have counts as impure.
pub(crate) fn watched_are_pure(module: &Module) -> bool {
    WATCHED.with(|w| {
        let watched = w.borrow();
        let solved = STATE.with(|s| solve::run(module, &s.borrow()));
        !watched.is_empty()
            && watched.iter().all(|name| {
                let found = module.funcs.iter().position(|f| &f.name == name);
                found.is_some_and(|i| solved[i].set.without(Set::CONSOLE).is_empty())
            })
    })
}

/// Computes all sets and reports the functions that declare too little.
pub(crate) fn check(module: &Module, dg: &mut Diags) {
    if !are_used() {
        return;
    }
    STATE.with(|s| {
        let state = s.borrow();
        let solved = solve::run(module, &state);
        report::run(module, &solved, &state, dg);
    });
}
