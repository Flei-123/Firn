// SPDX-License-Identifier: MPL-2.0
//! Reading and writing `a[i]` and `s.f` at compile time.

use super::{Env, Execution};
use crate::ast::{Expr, ExprKind};
use crate::comptime_value::{coerce, follow, follow_mut, Error, Step, Value};
use crate::diag::Span;

impl Execution<'_> {
    /// The variable a place starts at and the way from it to the element.
    fn path<'e>(&mut self, e: &'e Expr, env: &mut Env, depth: u32) -> Result<(&'e Expr, Vec<Step>), Error> {
        let mut steps: Vec<&Expr> = Vec::new();
        let mut cur = e;
        while let ExprKind::Index(base, _) | ExprKind::Field(base, _, _) = &cur.kind {
            steps.push(cur);
            cur = base;
        }
        let mut path = Vec::with_capacity(steps.len());
        for step in steps.into_iter().rev() {
            path.push(match &step.kind {
                ExprKind::Field(_, name, _) => Step::Field(name.clone()),
                ExprKind::Index(_, index) => Step::Index(self.expr(index, env, depth)?),
                _ => continue,
            });
        }
        Ok((cur, path))
    }

    pub(super) fn read_place(&mut self, e: &Expr, env: &mut Env, depth: u32) -> Result<Value, Error> {
        let (root, path) = self.path(e, env, depth)?;
        if let ExprKind::Ident(n) = &root.kind {
            for level in env.iter().rev() {
                if let Some(slot) = level.get(n) {
                    return follow(&slot.value, &path, e.span).cloned();
                }
            }
        }
        let base = self.value(root, env, depth)?;
        follow(&base, &path, e.span).cloned()
    }

    pub(super) fn store(
        &mut self,
        target: &Expr,
        env: &mut Env,
        depth: u32,
        span: Span,
        make: impl FnOnce(&Value) -> Result<Value, Error>,
    ) -> Result<(), Error> {
        let (root, path) = self.path(target, env, depth)?;
        let ExprKind::Ident(name) = &root.kind else {
            return Err((
                span,
                "comptime: only assignments to a local variable or a part of one (no pointer)".to_string(),
            ));
        };
        for level in env.iter_mut().rev() {
            if let Some(slot) = level.get_mut(name) {
                let (cell, shape) = follow_mut(&mut slot.value, slot.shape.clone(), &path, span)?;
                let new = make(cell)?;
                *cell = coerce(new, &shape);
                return Ok(());
            }
        }
        Err((span, format!("comptime: '{}' is not a local variable", name)))
    }
}
