// SPDX-License-Identifier: MPL-2.0
//! Result types that an `.await` can be inferred from.

use super::MARKER;
use crate::ast::*;
use crate::fx::HashMap;

/// What `Fut[T]` is called after generic instantiation.
const FUTURE_PREFIX: &str = "Fut__";

pub(super) struct Sigs {
    ret: HashMap<String, TypeExpr>,
}

fn future_value(name: &str, span: crate::diag::Span) -> Option<TypeExpr> {
    name.strip_prefix(FUTURE_PREFIX).map(|t| TypeExpr::Named(t.to_string(), span))
}

impl Sigs {
    /// `async fn`s and functions returning `*mut Fut[T]` of this module.
    pub(super) fn new(funcs: &[FnDecl]) -> Sigs {
        let mut ret = HashMap::default();
        for f in funcs {
            let Some(r) = &f.ret else { continue };
            if f.attrs.iter().any(|a| a.name == MARKER) {
                ret.insert(f.name.clone(), r.clone());
                continue;
            }
            if let TypeExpr::Ptr { inner, .. } = r {
                if let TypeExpr::Named(n, sp) = &**inner {
                    if let Some(t) = future_value(n, *sp) {
                        ret.insert(f.name.clone(), t);
                    }
                }
            }
        }
        Sigs { ret }
    }

    pub(super) fn of_expr(&self, e: &Expr, declared: &HashMap<String, TypeExpr>) -> Option<TypeExpr> {
        match &e.kind {
            ExprKind::Call(name, _, _) => self.ret.get(name).cloned(),
            ExprKind::Ident(n) => match declared.get(n)? {
                TypeExpr::Ptr { inner, .. } => match &**inner {
                    TypeExpr::Named(t, sp) => future_value(t, *sp),
                    _ => None,
                },
                TypeExpr::Named(t, sp) => future_value(t, *sp),
                _ => None,
            },
            _ => None,
        }
    }
}
