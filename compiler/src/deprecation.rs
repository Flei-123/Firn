// SPDX-License-Identifier: MPL-2.0
//! `#[deprecated]` and `#[deprecated("use x")]` (docs/DEPRECATED.md, r1548).
//!
//! Using a marked function, method or function value warns once per place. A
//! warning never changes the exit code. Twin of `bin/deprecation.fi`; both
//! print the same line.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::FnDecl;
use crate::diag::{Diags, Span};

pub(crate) const ATTR: &str = "deprecated";

thread_local! {
    /// Function name -> the text of the notice (may be empty).
    static MARKED: RefCell<HashMap<String, String>> = RefCell::default();
    /// Places already reported; the type check may look at one call twice.
    static REPORTED: RefCell<HashSet<(u32, u32, u32)>> = RefCell::default();
}

pub(crate) fn register(f: &FnDecl) {
    if let Some(a) = f.attrs.iter().find(|a| a.name == ATTR) {
        let note = a.args.first().cloned().unwrap_or_default();
        MARKED.with(|m| m.borrow_mut().insert(f.name.clone(), note));
    }
}

fn note_of(name: &str) -> Option<String> {
    MARKED.with(|m| m.borrow().get(name).cloned())
}

/// The program uses `name` at `span`. Silent inside another deprecated function
/// and in files that are not the program's own: nobody can fix those here.
pub(crate) fn note_use(dg: &Diags, name: &str, span: Span) {
    let Some(note) = note_of(name) else { return };
    if note_of(&crate::impls::current_function()).is_some() || !crate::unsafety::is_user_file(span.file) {
        return;
    }
    if !REPORTED.with(|r| r.borrow_mut().insert((span.file, span.line, span.col))) {
        return;
    }
    // A cache hit would hide the warning, so this build is not stored.
    crate::buildcache::taint();
    let shown = name.replace(crate::impls::SEP, ".");
    let tail = if note.is_empty() { String::new() } else { format!(": {}", note) };
    eprintln!("{}:{}:{}: warning: '{}' is deprecated{}", dg.file_name(span.file), span.line, span.col, shown, tail);
}
