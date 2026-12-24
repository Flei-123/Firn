// SPDX-License-Identifier: MPL-2.0
//! Moves every nested `.await` of a statement into a temporary in front of it.

use super::{await_inner, AWAIT};
use crate::ast::*;
use crate::diag::Span;

const TEMP_PREFIX: &str = "__aw";

pub(super) struct Hoist {
    temps: u32,
    next_id: u32,
}

impl Hoist {
    pub(super) fn new(next_id: u32) -> Hoist {
        Hoist { temps: 0, next_id }
    }

    pub(super) fn next_id(&self) -> u32 {
        self.next_id
    }

    pub(super) fn ids_mut(&mut self) -> &mut u32 {
        &mut self.next_id
    }

    /// A new expression node with an id of its own.
    pub(super) fn expr_of(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = self.next_id;
        self.next_id += 1;
        Expr { id, span, kind }
    }

    /// The temporaries, then the statement itself. A `while` condition is not
    /// touched here: it has to be awaited again in every round.
    pub(super) fn stmt(&mut self, mut s: Stmt) -> Vec<Stmt> {
        let mut pre = Vec::new();
        match &mut s {
            Stmt::Let { init, .. } => self.root(init, &mut pre),
            Stmt::Assign { value, .. } => self.root(value, &mut pre),
            Stmt::AssignOp { value, .. } => self.operand(value, &mut pre),
            Stmt::Expr(e) => self.root(e, &mut pre),
            Stmt::Return { value: Some(v), .. } => self.root(v, &mut pre),
            Stmt::If { cond, .. } => self.operand(cond, &mut pre),
            Stmt::For { start, end, .. } => {
                self.operand(start, &mut pre);
                self.operand(end, &mut pre);
            }
            _ => {}
        }
        pre.push(s);
        pre
    }

    pub(super) fn expr(&mut self, e: &mut Expr) -> Vec<Stmt> {
        let mut pre = Vec::new();
        self.operand(e, &mut pre);
        pre
    }

    /// The outermost `.await` of a statement stays where it is.
    fn root(&mut self, e: &mut Expr, pre: &mut Vec<Stmt>) {
        match &mut e.kind {
            ExprKind::Field(inner, name, _) if name == AWAIT => self.operand(inner, pre),
            _ => self.operand(e, pre),
        }
    }

    fn operand(&mut self, e: &mut Expr, pre: &mut Vec<Stmt>) {
        match &mut e.kind {
            ExprKind::Unary(_, a)
            | ExprKind::Cast(a, _)
            | ExprKind::Field(a, _, _)
            | ExprKind::Text(_, a)
            | ExprKind::Named(_, a, _) => self.operand(a, pre),
            ExprKind::Binary(op, a, b) => {
                self.operand(a, pre);
                if !matches!(op, BinOp::LAnd | BinOp::LOr) {
                    self.operand(b, pre);
                }
            }
            ExprKind::Index(a, b) | ExprKind::ArrayRepeat(a, b) => {
                self.operand(a, pre);
                self.operand(b, pre);
            }
            ExprKind::IfElse(c, _, _) => self.operand(c, pre),
            ExprKind::Call(_, xs, _) | ExprKind::Syscall(xs) | ExprKind::ArrayLit(xs) => {
                for x in xs.iter_mut() {
                    self.operand(x, pre);
                }
            }
            ExprKind::StructLit(_, fields, _) => {
                for (_, x, _) in fields.iter_mut() {
                    self.operand(x, pre);
                }
            }
            _ => {}
        }
        if await_inner(e).is_some() {
            self.extract(e, pre);
        }
    }

    fn extract(&mut self, e: &mut Expr, pre: &mut Vec<Stmt>) {
        let name = format!("{}{}", TEMP_PREFIX, self.temps);
        self.temps += 1;
        let ident = self.expr_of(e.span, ExprKind::Ident(name.clone()));
        let awaited = std::mem::replace(e, ident);
        let span = awaited.span;
        pre.push(Stmt::Let { name, mutable: false, ty: None, init: awaited, span });
    }
}
