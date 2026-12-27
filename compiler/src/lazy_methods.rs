// SPDX-License-Identifier: MPL-2.0
//! Generated instances count only when they are used (r1734).
//!
//! `mono.rs` expands every method with the struct instance, because the receiver types are
//! not known there. For some type arguments a method can be wrong although nobody calls it:
//! `Option[Vec[i32]].or` would copy a move-only value. So when the type check fails, the
//! instances (methods and the generic functions behind them) that no other function reaches
//! are removed and the check runs again.
//! A program without errors is checked exactly once and is not changed.

use crate::ast::Program;
use crate::diag::Diags;
use crate::fx::{HashMap, HashSet};
use crate::sema::TypeInfo;
use std::cell::RefCell;

thread_local! {
    static INSTANCES: RefCell<HashSet<String>> = RefCell::new(HashSet::default());
    static REMOVED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn hook_reset() {
    INSTANCES.with(|s| s.borrow_mut().clear());
    REMOVED.with(|r| r.borrow_mut().clear());
}

/// Functions the type check no longer sees. They exist all the same, so a list of what a
/// type offers has to name them.
pub(crate) fn removed() -> Vec<String> {
    REMOVED.with(|r| r.borrow().clone())
}

/// `mono.rs` generated the function `name` from a template.
pub(crate) fn note(name: &str) {
    INSTANCES.with(|s| s.borrow_mut().insert(name.to_string()));
}

pub(crate) fn is_instance(name: &str) -> bool {
    INSTANCES.with(|s| s.borrow().contains(name))
}

/// `sema::check` for the final program.
pub(crate) fn check(prog: &mut Program, dg: &mut Diags) -> Option<TypeInfo> {
    if INSTANCES.with(|s| s.borrow().is_empty()) {
        return crate::sema::check(prog, dg);
    }
    let messages = dg.count();
    let state = crate::gc::snapshot();
    crate::impls::log_begin();
    let info = crate::sema::check(prog, dg);
    let uses = crate::impls::log_take_uses();
    if dg.count() == messages {
        crate::recheck::note_uses(&uses);
        return info;
    }
    if !remove_unused(prog, uses) {
        return info;
    }
    dg.keep_first(messages);
    crate::gc::restore(state);
    crate::sema::check(prog, dg)
}

/// Removes the instances nothing reaches. `uses` = (user, used function).
fn remove_unused(prog: &mut Program, uses: Vec<(String, String)>) -> bool {
    let mut edges: HashMap<String, Vec<String>> = HashMap::default();
    for (user, used) in uses {
        edges.entry(user).or_default().push(used);
    }
    // a destructor is called by the compiler, no call in the source names it
    let is_root = |n: &str, is_lazy: bool| !is_lazy || n.ends_with("__drop");
    let roots = prog.funcs.iter().filter(|f| is_root(&f.name, is_instance(&f.name)));
    let mut queue: Vec<String> = roots.map(|f| f.name.clone()).collect();
    crate::recheck::each_passed_function(|name, is_lazy, used| {
        queue.extend(is_root(name, is_lazy).then(|| name.to_string()));
        edges.entry(name.to_string()).or_default().extend(used.iter().map(|u| u.to_string()));
    });
    queue.push(String::new()); // constants and statics
    let mut reached: HashSet<String> = queue.iter().cloned().collect();
    while let Some(user) = queue.pop() {
        for used in edges.remove(&user).unwrap_or_default() {
            if reached.insert(used.clone()) {
                queue.push(used);
            }
        }
    }
    let unused = |f: &crate::ast::FnDecl| !reached.contains(&f.name);
    let names: Vec<String> = prog.funcs.iter().filter(|f| unused(f)).map(|f| f.name.clone()).collect();
    prog.funcs.retain(|f| !unused(f));
    let is_one = !names.is_empty();
    REMOVED.with(|r| *r.borrow_mut() = names);
    is_one
}
