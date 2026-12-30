// SPDX-License-Identifier: MPL-2.0
//! `--require-needs`: every exported function of the project's own files has a
//! clause. Checked per file on the parsed program, before names are mangled and
//! export lists are gone. firnc1: `effectrequire.fi`.

use std::cell::{Cell, RefCell};

use crate::ast::{FnDecl, Program};
use crate::diag::{Diags, Span};
use crate::fx::HashSet;

thread_local! {
    static REQUIRED: Cell<bool> = const { Cell::new(false) };
    static OWN_FILES: RefCell<HashSet<u32>> = RefCell::new(HashSet::default());
}

pub(crate) fn require() {
    REQUIRED.with(|r| r.set(true));
}

pub(super) fn is_required() -> bool {
    REQUIRED.with(Cell::get)
}

pub(crate) fn set_own_files(ids: impl IntoIterator<Item = u32>) {
    OWN_FILES.with(|f| *f.borrow_mut() = ids.into_iter().collect());
}

/// `prog` is the parsed program of the one file `file`.
pub(crate) fn exported(prog: &Program, file: u32, dg: &mut Diags) {
    if !is_required() || !OWN_FILES.with(|f| f.borrow().contains(&file)) {
        return;
    }
    let templates = crate::sema_generic::fn_templates_the_file(file);
    for (name, _) in &prog.exports {
        if let Some(f) = prog.funcs.iter().find(|f| f.name == *name) {
            expect_clause(f, dg);
        } else if templates.contains(name) {
            crate::sema_generic::with_fn_template(name, |f| expect_clause(f, dg));
        }
    }
}

fn expect_clause(f: &FnDecl, dg: &mut Diags) {
    if f.body.stmts.iter().any(|s| super::clause_of(s).is_some()) {
        return;
    }
    let span: Span = f.span;
    dg.error_help(
        span,
        format!("exported function '{}' has no 'needs' or 'assumes' clause", f.name),
        "start with 'needs nothing'; the compiler then names what is missing",
    );
}
