// SPDX-License-Identifier: MPL-2.0
//! The two places where the type checker has to know about `async fn`.

use crate::ast::FnDecl;
use crate::diag::Span;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

/// What the cell of a `Fut[T]` is called after generic instantiation.
const CELL_PREFIX: &str = "FutCell__";

fn value_of(tcx: &TypeCtx, fut: &Type) -> Option<Type> {
    let Type::Ptr { inner, .. } = fut else { return None };
    let Type::Struct(i) = **inner else { return None };
    let s = tcx.structs.get(i).filter(|s| s.name.starts_with(CELL_PREFIX))?;
    s.field("val").map(|f| f.ty.clone())
}

/// The type `return` has to deliver inside `f`; `sig_ret` is what callers see.
pub(crate) fn body_ret(f: &FnDecl, sig_ret: &Type, tcx: &TypeCtx) -> Type {
    if !super::is_async(f) {
        return sig_ret.clone();
    }
    value_of(tcx, sig_ret).unwrap_or(Type::Error)
}

/// `fut.await`.
pub(crate) fn await_type(ck: &mut Checker, base: &Type, span: Span) -> Type {
    if let Some(t) = value_of(&ck.tcx, base) {
        return t;
    }
    if !base.is_error() {
        let found = ck.tcx.name_of(base);
        ck.dg.error_help(span, format!("`.await` needs a `Fut[T]`, found {}", found), "await the result of an `async fn`");
    }
    Type::Error
}
