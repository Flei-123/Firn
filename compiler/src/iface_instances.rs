// SPDX-License-Identifier: MPL-2.0
//! `impl Show for Box[T] where T: Show`: one `impl` block for every instance of a generic type.
//!
//! The methods are templates of `Box` like those of `impl Box[T]`; a bound on a parameter keeps
//! them away from the instances that do not satisfy it. This module answers which instances
//! implement the interface: by name for the bound checks during monomorphization, and as a
//! list for the type checker, which knows every instance.

use std::cell::RefCell;

use crate::ast::TypeExpr;
use crate::diag::Span;
use crate::sema_generic::{self as generic, TyParam};

#[derive(Clone)]
struct GenericImpl {
    iface: String,
    base: String,
    params: Vec<TyParam>,
    /// names of the methods the interface has (its methods of the block and defaults)
    methods: Vec<String>,
    span: Span,
}

thread_local! {
    static IMPLS: RefCell<Vec<GenericImpl>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn reset() {
    IMPLS.with(|r| r.borrow_mut().clear());
}

/// Registers one block; `false` = `base` already implements `iface`.
pub(crate) fn remember(iface: &str, base: &str, params: &[TyParam], methods: Vec<String>, span: Span) -> bool {
    IMPLS.with(|r| {
        let mut impls = r.borrow_mut();
        if impls.iter().any(|i| i.iface == iface && i.base == base) {
            return false;
        }
        let (iface, base) = (iface.to_string(), base.to_string());
        impls.push(GenericImpl { iface, base, params: params.to_vec(), methods, span });
        true
    })
}

fn all() -> Vec<GenericImpl> {
    IMPLS.with(|r| r.borrow().clone())
}

/// Is `base.method` part of an interface implementation? Method tables refer to such
/// methods, so their instances are type checked even when nothing calls them.
pub(crate) fn is_interface_method(base: &str, method: &str) -> bool {
    IMPLS.with(|r| r.borrow().iter().any(|i| i.base == base && i.methods.iter().any(|m| m == method)))
}

/// Has `base` a block for `iface` at all (its bounds may still exclude an instance)?
pub(crate) fn declared(iface: &str, ty_name: &str) -> bool {
    generic::instantiation(ty_name).is_some_and(|inst| all().iter().any(|g| g.iface == iface && g.base == inst.base))
}

/// Is `ty_name` an instance (`Box__i32`) that one of the blocks implements `iface` for?
pub(crate) fn covers(iface: &str, ty_name: &str) -> bool {
    let Some(inst) = generic::instantiation(ty_name) else {
        return false;
    };
    all().iter().any(|g| g.iface == iface && g.base == inst.base && holds(g, &inst.args))
}

fn holds(g: &GenericImpl, args: &[TypeExpr]) -> bool {
    g.params.len() == args.len()
        && g.params.iter().zip(args).all(|(p, a)| p.bounds.iter().all(|b| crate::mono::bound_holds(a, b)))
}

/// Every concrete instance with its interface: `(iface, instance, position of the block)`.
pub(crate) fn concrete() -> Vec<(String, String, Span)> {
    let impls = all();
    let mut out = Vec::new();
    for (name, inst) in generic::instantiations() {
        if inst.is_abstract || inst.is_fn {
            continue;
        }
        for g in impls.iter().filter(|g| g.base == inst.base && holds(g, &inst.args)) {
            out.push((g.iface.clone(), name.clone(), g.span));
        }
    }
    out
}
