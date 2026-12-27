// SPDX-License-Identifier: MPL-2.0
//! Condition expressions back to source spelling, for messages. Printed from
//! the tree (not cut from the source) so that both compilers agree.

use crate::ast::{Expr, ExprKind, UnOp};

pub(super) fn show(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Ident(n) => source_name(n).to_string(),
        ExprKind::Unary(op, a) => {
            let sign = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
                UnOp::BitNot => "~",
                UnOp::AddrOf => "&",
                UnOp::InoutOf => "inout ",
                UnOp::Deref => "",
            };
            format!("{sign}{}", operand(a))
        }
        ExprKind::Binary(op, a, b) => format!("{} {} {}", operand(a), op.text(), operand(b)),
        ExprKind::Field(b, f, _) => format!("{}.{f}", operand(b)),
        ExprKind::Index(b, i) => format!("{}[{}]", operand(b), show(i)),
        ExprKind::Call(n, args, _) => call(n, args),
        ExprKind::Cast(a, _) => show(a),
        _ => "..".to_string(),
    }
}

fn operand(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Binary(..) => format!("({})", show(e)),
        _ => show(e),
    }
}

fn call(name: &str, args: &[Expr]) -> String {
    let list = |a: &[Expr]| a.iter().map(show).collect::<Vec<_>>().join(", ");
    match (name.strip_prefix("method "), args.split_first()) {
        (Some(m), Some((recv, rest))) => format!("{}.{m}({})", operand(recv), list(rest)),
        _ => format!("{name}({})", list(args)),
    }
}

/// Names the desugaring invented are shown as the user wrote them.
pub(super) fn source_name(n: &str) -> &str {
    if n == super::RESULT {
        "result"
    } else {
        n
    }
}
