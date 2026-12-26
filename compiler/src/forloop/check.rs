// SPDX-License-Identifier: MPL-2.0
//! The type checker meets a marker: either as the probe of `lambda.rs` (which needs the
//! type of the source to resolve it) or in a tool that checks without that pass (LSP).
//! A compile that goes on to lowering never contains one.

use super::source::Source;
use crate::ast::{Block, Expr, ExprId, ExprKind, Stmt};
use crate::fx::HashMap;
use crate::sema::Checker;
use crate::types::Type;
use std::cell::RefCell;

thread_local! {
    static SOURCES: RefCell<HashMap<ExprId, Source>> = RefCell::new(HashMap::default());
}

/// The source types recorded since the last call.
pub(crate) fn take_sources() -> HashMap<ExprId, Source> {
    SOURCES.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

impl Checker<'_> {
    /// Checks a marker loop without knowing what its items are.
    pub(crate) fn check_for_marker(&mut self, source: &Expr, body: &Block) {
        let t = self.expr(source, None);
        let t = match t {
            Type::Ptr { inner, .. } => *inner,
            other => other,
        };
        let seen = match &t {
            Type::Struct(i) => Source::Struct(self.tcx.structs[*i].name.clone()),
            Type::Error => Source::Unknown,
            _ => Source::Other,
        };
        if !matches!(t, Type::Struct(_) | Type::Array(..) | Type::Error) {
            let found = self.tcx.name_of(&t);
            self.dg.error(source.span, format!("'for ... in' needs an array, found {}", found));
        }
        SOURCES.with(|s| s.borrow_mut().insert(source.id, seen));
        self.scopes.push(HashMap::default());
        for s in &body.stmts {
            // the items get the error type, so nothing that uses them reports again
            if let Stmt::Let { init, .. } = s {
                if let ExprKind::Ident(n) = &init.kind {
                    if super::is_item(n) {
                        self.declare_var(n, Type::Error, false, init.span);
                    }
                }
            }
        }
        self.check_block(body, true);
        self.scopes.pop();
    }
}
