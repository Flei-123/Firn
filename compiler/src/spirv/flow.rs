// SPDX-License-Identifier: MPL-2.0
//! Structured control flow: `if`, `while`, `for`, `break`, `continue`. SPIR-V wants every branch to name its merge block,
//! and a loop to name the block that `continue` jumps to.

use super::body::LoopLabels;
use super::module::Scalar;
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{BinOp, Block, Expr, Stmt};
use crate::diag::Span;

impl<'a> Translator<'a> {
    pub(crate) fn if_stmt(&mut self, cond: &Expr, then: &Block, els: Option<&Stmt>) -> Result<(), Error> {
        let c = self.expr(cond)?;
        let yes = self.module.fresh();
        let merge = self.module.fresh();
        let no = if els.is_some() { self.module.fresh() } else { merge };
        self.body.emit(OP_SELECTION_MERGE, &[merge, 0]);
        self.body.terminate(OP_BRANCH_CONDITIONAL, &[c, yes, no]);
        self.body.start_block(yes);
        self.scoped(then)?;
        let mut reaches_merge = !self.body.terminated || els.is_none();
        self.body.branch(merge);
        if let Some(other) = els {
            self.body.start_block(no);
            self.statement(other)?;
            reaches_merge |= !self.body.terminated;
            self.body.branch(merge);
        }
        self.body.start_block(merge);
        if !reaches_merge {
            // Both arms left: the merge block has to exist but is never entered.
            self.body.terminate(OP_UNREACHABLE, &[]);
        }
        Ok(())
    }

    pub(crate) fn while_loop(&mut self, cond: &Expr, body: &Block) -> Result<(), Error> {
        self.looped(|t| t.expr(cond), |t| t.scoped(body), |_| Ok(()))
    }

    /// `for name in start..end`: the end is evaluated once.
    pub(crate) fn for_loop(&mut self, name: &str, start: &Expr, end: &Expr, body: &Block) -> Result<(), Error> {
        let ty = self.type_of(start)?;
        let first = self.expr(start)?;
        let last = self.expr(end)?;
        self.body.scopes.push(Default::default());
        let var = self.declare(name, ty, first);
        let done = self.looped(
            |t| {
                let i = t.load(ty, var);
                t.compare(BinOp::Lt, ty, i, last, end.span)
            },
            |t| t.scoped(body),
            |t| {
                let i = t.load(ty, var);
                let one = t.module.constant(ty, 1);
                let next = t.arithmetic(BinOp::Add, ty, i, one, start.span)?;
                t.store(var, next);
                Ok(())
            },
        );
        self.body.scopes.pop();
        done
    }

    /// header -> condition -> body -> continue block -> header.
    fn looped(
        &mut self,
        cond: impl FnOnce(&mut Self) -> Result<u32, Error>,
        body: impl FnOnce(&mut Self) -> Result<(), Error>,
        step: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let header = self.module.fresh();
        let check = self.module.fresh();
        let inside = self.module.fresh();
        let next = self.module.fresh();
        let merge = self.module.fresh();
        self.body.branch(header);
        self.body.start_block(header);
        self.body.emit(OP_LOOP_MERGE, &[merge, next, 0]);
        self.body.branch(check);
        self.body.start_block(check);
        let c = cond(self)?;
        self.body.terminate(OP_BRANCH_CONDITIONAL, &[c, inside, merge]);
        self.body.start_block(inside);
        self.body.loops.push(LoopLabels { merge, next });
        let done = body(self);
        self.body.loops.pop();
        done?;
        self.body.branch(next);
        self.body.start_block(next);
        step(self)?;
        self.body.branch(header);
        self.body.start_block(merge);
        Ok(())
    }

    pub(crate) fn jump(&mut self, span: Span, depth: u32, is_break: bool) -> Result<(), Error> {
        let target = self.body.loops.last().copied().filter(|_| depth == 0);
        let Some(labels) = target else {
            return Err(Error::new(span, "a kernel can only leave or continue the innermost loop"));
        };
        self.body.branch(if is_break { labels.merge } else { labels.next });
        Ok(())
    }

    /// `a && b`, `a || b`: the right side runs only when it decides, so it may guard a buffer access.
    pub(crate) fn short_circuit(&mut self, is_and: bool, left: &Expr, right: &Expr) -> Result<u32, Error> {
        let l = self.expr(left)?;
        let from_left = self.body.block;
        let more = self.module.fresh();
        let merge = self.module.fresh();
        let (yes, no) = if is_and { (more, merge) } else { (merge, more) };
        self.body.emit(OP_SELECTION_MERGE, &[merge, 0]);
        self.body.terminate(OP_BRANCH_CONDITIONAL, &[l, yes, no]);
        self.body.start_block(more);
        let r = self.expr(right)?;
        let from_right = self.body.block;
        self.body.branch(merge);
        self.body.start_block(merge);
        let t = self.module.scalar(Scalar::Bool);
        Ok(self.value(OP_PHI, t, &[l, from_left, r, from_right]))
    }
}
