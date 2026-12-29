// SPDX-License-Identifier: MPL-2.0
//! Statements: declarations, assignments and returns. Branches and loops are in `flow.rs`.

use super::body::Name;
use super::module::Scalar;
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{BinOp, Block, Expr, ExprKind, Stmt, UnOp};

impl<'a> Translator<'a> {
    /// The statements of a block in the current scope. Code behind a jump is dropped.
    pub(crate) fn statements(&mut self, block: &Block) -> Result<(), Error> {
        for s in &block.stmts {
            if self.body.terminated {
                break;
            }
            self.statement(s)?;
        }
        Ok(())
    }

    pub(crate) fn scoped(&mut self, block: &Block) -> Result<(), Error> {
        self.body.scopes.push(Default::default());
        let done = self.statements(block);
        self.body.scopes.pop();
        done
    }

    pub(crate) fn statement(&mut self, s: &Stmt) -> Result<(), Error> {
        match s {
            Stmt::Let { name, init, .. } => {
                let ty = self.type_of(init)?;
                let value = self.expr(init)?;
                self.declare(name, ty, value);
            }
            Stmt::Assign { target, value, .. } => {
                let (place, _) = self.place(target)?;
                let v = self.expr(value)?;
                self.store(place, v);
            }
            Stmt::AssignOp { target, op, value, .. } => self.compound(target, *op, value)?,
            Stmt::Step { target, up, .. } => self.step(target, *up)?,
            Stmt::If { cond, then, els, .. } => self.if_stmt(cond, then, els.as_deref())?,
            Stmt::While { cond, body, .. } => self.while_loop(cond, body)?,
            Stmt::For { name, start, end, body, inclusive, span, .. } => {
                if *inclusive {
                    return Err(Error::new(*span, "a kernel loop is half open: use `a..b`"));
                }
                self.for_loop(name, start, end, body)?;
            }
            Stmt::Break(span, depth) => self.jump(*span, *depth, true)?,
            Stmt::Continue(span, depth) => self.jump(*span, *depth, false)?,
            Stmt::Return { value: None, .. } => self.body.terminate(OP_RETURN, &[]),
            Stmt::Return { value: Some(v), .. } => {
                let v = self.expr(v)?;
                self.body.terminate(OP_RETURN_VALUE, &[v]);
            }
            Stmt::Expr(e) => self.call_statement(e)?,
            Stmt::Block(b) => self.scoped(b)?,
            Stmt::Defer(_, _, span) | Stmt::Error(span) => {
                return Err(Error::new(*span, "this statement is not supported in a kernel"));
            }
        }
        Ok(())
    }

    /// The pointer an assignment writes to, and the type behind it.
    fn place(&mut self, target: &Expr) -> Result<(u32, Scalar), Error> {
        match &target.kind {
            ExprKind::Ident(name) => match self.body.lookup(name) {
                Some(Name::Local { var, ty }) => Ok((var, ty)),
                _ => Err(Error::new(target.span, format!("'{}' cannot be assigned in a kernel", name))),
            },
            ExprKind::Unary(UnOp::Deref, pointer) => self.element(pointer),
            _ => Err(Error::new(target.span, "a kernel assigns to a local or to `*(buffer + index)`")),
        }
    }

    /// The place is computed once, also for `*(p + f()) += 1`.
    fn compound(&mut self, target: &Expr, op: BinOp, value: &Expr) -> Result<(), Error> {
        let (place, ty) = self.place(target)?;
        let old = self.load(ty, place);
        let v = self.expr(value)?;
        let new = self.arithmetic(op, ty, old, v, target.span)?;
        self.store(place, new);
        Ok(())
    }

    fn step(&mut self, target: &Expr, up: bool) -> Result<(), Error> {
        let (place, ty) = self.place(target)?;
        let old = self.load(ty, place);
        let one = self.module.constant(ty, 1);
        let op = if up { BinOp::Add } else { BinOp::Sub };
        let new = self.arithmetic(op, ty, old, one, target.span)?;
        self.store(place, new);
        Ok(())
    }

    fn call_statement(&mut self, e: &Expr) -> Result<(), Error> {
        match &e.kind {
            ExprKind::Call(name, args, span) => self.call_helper(name, args, *span).map(|_| ()),
            _ => Err(Error::new(e.span, "only calls can stand alone in a kernel")),
        }
    }
}
