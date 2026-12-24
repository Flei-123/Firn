// SPDX-License-Identifier: MPL-2.0
use crate::ast::{Block, Expr, ExprKind, Stmt};
use crate::diag::Span;
use crate::sema::Checker;
use crate::sema_match::{match_index_of, match_info, Arm, MatchKind};
use crate::types::Type;

pub(crate) struct ArmTypes {
    kind: MatchKind,
    hint: Option<Type>,
    ty: Option<Type>,
    failed: bool,
}

impl ArmTypes {
    pub(crate) fn new(kind: MatchKind, hint: Option<Type>) -> ArmTypes {
        ArmTypes { kind, hint, ty: None, failed: false }
    }

    pub(crate) fn add(&mut self, ck: &mut Checker, arm: &Arm) {
        let want = self.ty.clone().or_else(|| self.hint.clone());
        let (t, span) = match check_value_block(ck, &arm.body, want.as_ref()) {
            Some(x) => x,
            None => return,
        };
        if t.is_error() {
            self.failed = true;
            return;
        }
        let first = match &self.ty {
            Some(first) => first.clone(),
            None => {
                self.ty = Some(t);
                return;
            }
        };
        if !crate::sema::compatible(&first, &t) {
            self.failed = true;
            ck.dg.error_note(
                span,
                format!(
                    "the arms of the 'match' expression have different types: '{}' and '{}'",
                    ck.tcx.name_of(&first),
                    ck.tcx.name_of(&t)
                ),
                "all arms have to produce the same type; there is no implicit conversion",
            );
        }
    }

    pub(crate) fn result(self) -> Type {
        if self.failed {
            return Type::Error;
        }
        match (self.ty, self.kind) {
            (Some(t), _) => t,
            // Every arm leaves: the expression has whatever type is wanted.
            (None, MatchKind::Value) => self.hint.unwrap_or(Type::Void),
            (None, _) => Type::Void,
        }
    }
}

fn check_value_block(ck: &mut Checker, body: &Block, hint: Option<&Type>) -> Option<(Type, Span)> {
    // HOOK fehlerunionen: where `()` is wanted no value is missing.
    let unit = hint == Some(&Type::Void);
    let (last, init) = match body.stmts.split_last() {
        Some(parts) => parts,
        None if unit => return Some((Type::Void, body.end)),
        None => return Some((no_value(ck, body.end), body.end)),
    };
    for s in init {
        ck.check_stmt(s);
    }
    match last {
        Stmt::Expr(e) => {
            let t = ck.expr(e, hint);
            if matches!(t, Type::Void) && !unit {
                ck.dg.error_note(
                    e.span,
                    "this expression has no value".to_string(),
                    "a value block has to end with an expression that produces a value, \
                     or leave it with return, break or continue",
                );
                return Some((Type::Error, e.span));
            }
            Some((t, e.span))
        }
        Stmt::Return { .. } | Stmt::Break(_) | Stmt::Continue(_) => {
            ck.check_stmt(last);
            None
        }
        other => {
            ck.check_stmt(other);
            if unit {
                return Some((Type::Void, other.span()));
            }
            Some((no_value(ck, other.span()), other.span()))
        }
    }
}

fn no_value(ck: &mut Checker, at: Span) -> Type {
    ck.dg.error_note(
        at,
        "a block that yields a value has to end with an expression".to_string(),
        "write the value as the last line of the block, or leave it with return, break or continue",
    );
    Type::Error
}

pub(crate) fn diverges(e: &Expr) -> bool {
    let info = match &e.kind {
        ExprKind::Call(name, _, _) => match_index_of(name).and_then(match_info),
        _ => None,
    };
    match info {
        Some(info) if info.kind == MatchKind::Block => info
            .arms
            .first()
            .and_then(|arm| arm.body.stmts.last())
            .is_some_and(|s| matches!(s, Stmt::Return { .. } | Stmt::Break(_) | Stmt::Continue(_))),
        _ => false,
    }
}
