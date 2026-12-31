// SPDX-License-Identifier: MPL-2.0
//! Unary, binary and conversion operators of the compile time interpreter,
//! over integers and floating point.

use crate::ast::{BinOp, TypeExpr, UnOp};
use crate::comptime_value::{to_int, Error, Value};
use crate::diag::Span;
use crate::types::Type;

/// An `f32` result is rounded after every operation, like the machine does.
pub(crate) fn float(v: f64, single: bool) -> Value {
    Value::Float(if single { v as f32 as f64 } else { v }, single)
}

fn no<T>(span: Span, msg: &str) -> Result<T, Error> {
    Err((span, format!("comptime: {}", msg)))
}

pub(crate) fn unary(op: UnOp, v: Value, span: Span) -> Result<Value, Error> {
    if let Value::Float(x, single) = v {
        return match op {
            UnOp::Neg => Ok(Value::Float(-x, single)),
            _ => no(span, "this operator does not exist for floating point"),
        };
    }
    let v = to_int(v, span)?;
    match op {
        UnOp::Neg => Ok(Value::Int(-v)),
        UnOp::Not => Ok(Value::Int((v == 0) as i128)),
        UnOp::BitNot => Ok(Value::Int(!v)),
        _ => no(span, "pointer operations do not exist at compile time"),
    }
}

pub(crate) fn binary(op: BinOp, a: Value, b: Value, span: Span) -> Result<Value, Error> {
    let (Value::Float(x, single), Value::Float(y, _)) = (&a, &b) else {
        let (a, b) = (to_int(a, span)?, to_int(b, span)?);
        return Ok(Value::Int(crate::comptime::compute(op, a, b, span)?));
    };
    let (x, y, single) = (*x, *y, *single);
    let truth = |t: bool| Ok(Value::Int(t as i128));
    match op {
        // The f64 result of one f32 operation rounds to the exact f32 result.
        BinOp::Add => Ok(float(x + y, single)),
        BinOp::Sub => Ok(float(x - y, single)),
        BinOp::Mul => Ok(float(x * y, single)),
        BinOp::Div => Ok(float(x / y, single)),
        BinOp::Eq => truth(x == y),
        BinOp::Ne => truth(x != y),
        BinOp::Lt => truth(x < y),
        BinOp::Le => truth(x <= y),
        BinOp::Gt => truth(x > y),
        BinOp::Ge => truth(x >= y),
        _ => no(span, "this operator does not exist for floating point"),
    }
}

fn float_type(te: &TypeExpr) -> Option<Type> {
    match te {
        TypeExpr::Named(name, _) => crate::sema::prim_type(name),
        _ => None,
    }
}

/// `v as te`; `target` is the type the checker gave the conversion.
pub(crate) fn cast(v: Value, te: &TypeExpr, target: &Type, span: Span) -> Result<Value, Error> {
    let target = float_type(te).unwrap_or_else(|| target.clone());
    if target.is_float() {
        let x = match v {
            Value::Float(x, _) => x,
            other => to_int(other, span)? as f64,
        };
        return Ok(float(x, target == Type::F32));
    }
    let v = match v {
        Value::Float(x, _) if x.is_finite() && x.abs() < i64::MAX as f64 => x as i128,
        Value::Float(..) => return no(span, "the floating point value does not fit an integer"),
        other => to_int(other, span)?,
    };
    if target == Type::Bool {
        return Ok(Value::Int((v != 0) as i128));
    }
    Ok(Value::Int(crate::sema::comptime_wrap(v, &target)))
}
