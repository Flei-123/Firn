// SPDX-License-Identifier: MPL-2.0
//! Adapters for every iterator: `x.map(f)` on a type that only has `next` becomes
//! `IterPipe { src: x }.map(f)`, so all adapters live on one type (`lib/std/iter.fi`).

use crate::ast::{Expr, ExprKind, TypeExpr};
use crate::fx::HashMap;
use crate::sema_generic::{self as generic, Instantiation};

const PIPE: &str = "IterPipe";
const PIPE_FIELD: &str = "src";

/// Could `method` be an adapter at all? (cheap test before the receiver is typed)
pub(crate) fn is_adapter(method: &str) -> bool {
    let key = crate::impls::fn_name(PIPE, method);
    generic::generic_method_keys(method).iter().any(|k| *k == key)
}

/// Wraps `receiver` of type `owner` when it is an iterator without a method of that name.
pub(crate) fn wrap(
    method: &str,
    owner: &str,
    returns: &HashMap<String, TypeExpr>,
    receiver: &mut Expr,
    next_id: &mut u32,
) -> bool {
    let full = crate::impls::fn_name(owner, method);
    // the receiver's own method wins, whether it is plain or generic (`Type__m@file`)
    let own_generic = generic::generic_method_keys(method).iter().any(|k| k.split('@').next() == Some(full.as_str()));
    if returns.contains_key(&full) || own_generic || generic::instantiation(owner).is_some_and(|i| i.base == PIPE) {
        return false;
    }
    let Some(item) = item_of(owner, returns) else { return false };
    let at = receiver.span;
    let args = vec![TypeExpr::Named(owner.to_string(), at), item];
    let pipe = generic::mangle(PIPE, &args);
    generic::record_inst(&pipe, Instantiation { base: PIPE.to_string(), args, span: at, is_abstract: false, is_fn: false });
    let id = *next_id;
    *next_id += 1;
    let inner = std::mem::replace(receiver, Expr { id, span: at, kind: ExprKind::Int(0) });
    receiver.kind = ExprKind::StructLit(pipe, vec![(PIPE_FIELD.to_string(), inner, at)], at);
    true
}

/// The `T` of `fn next(*mut self) -> Option[T]`.
fn item_of(owner: &str, returns: &HashMap<String, TypeExpr>) -> Option<TypeExpr> {
    let TypeExpr::Named(result, _) = returns.get(&crate::impls::fn_name(owner, "next"))? else { return None };
    let inst = generic::instantiation(result)?;
    (inst.base == "Option").then(|| inst.args.first().cloned()).flatten()
}
