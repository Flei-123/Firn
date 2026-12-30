// SPDX-License-Identifier: MPL-2.0
//! `requires` / `ensures` / `#[no_panic]` (docs/CONTRACTS.md).
//!
//! `prepare` (before the type check) splits a function with a contract into
//! the user's body and checked entries, so that every way in which nobody
//! proved anything runs the checks. `prove` (after it) redirects the calls
//! it can prove past those checks.

mod desugar;
mod env;
mod linear;
pub(crate) mod lower;
pub(crate) mod parse;
mod purity;
mod term;
mod text;
mod walk;
mod walk_call;
mod walk_cond;
mod walk_loop;

use std::cell::RefCell;

use crate::ast::{ExprId, Program};
use crate::diag::Diags;
use crate::fx::{HashMap, HashSet};
use crate::sema::TypeInfo;

pub(crate) use desugar::{clauses_of, is_clause, pure_without_clauses};

/// Intrinsic call that stands for one run-time check.
pub(crate) const CHECK: &str = "__contract_check";
/// What `result` of an `ensures` is renamed to.
const RESULT: &str = "__result";

#[derive(Default)]
struct State {
    table: desugar::Table,
    /// Panic message of every check call.
    messages: HashMap<ExprId, String>,
    /// Checks (contract, bounds, arithmetic) that need no code.
    proven: HashSet<ExprId>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Strips the parser's markers and builds the checked entries.
pub(crate) fn prepare(prog: &mut Program, dg: &mut Diags) {
    STATE.with(|s| {
        let mut state = State::default();
        state.table = desugar::apply(prog, dg, &mut state.messages);
        *s.borrow_mut() = state;
    });
}

/// Test hook: proofs still reject programs, but no check is dropped, so a wrong
/// proof shows up as a difference in behaviour (tools/contracts/fuzz.py).
pub(crate) fn keep_checks() -> bool {
    std::env::var_os("FIRN_CONTRACT_KEEP_CHECKS").is_some()
}

/// Decides every contract obligation the compiler can see.
pub(crate) fn prove(prog: &mut Program, info: &TypeInfo, dg: &mut Diags) {
    STATE.with(|s| {
        let state = &mut *s.borrow_mut();
        if state.table.is_empty() {
            return;
        }
        crate::recheck::want_full("a proof needs the bodies of other functions");
        let outcome = walk::run(prog, info, &state.table, dg);
        if !keep_checks() {
            walk_call::redirect(prog, &outcome);
            state.proven = outcome.proven;
        }
        desugar::drop_unused(prog, &state.table);
    });
}

/// Does a function of this program have a contract?
pub(crate) fn are_used() -> bool {
    STATE.with(|s| !s.borrow().table.is_empty())
}

pub(crate) fn is_proven(id: ExprId) -> bool {
    STATE.with(|s| s.borrow().proven.contains(&id))
}

pub(crate) fn message(id: ExprId) -> String {
    STATE.with(|s| s.borrow().messages.get(&id).cloned().unwrap_or_default())
}
