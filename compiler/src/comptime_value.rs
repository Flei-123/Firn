use crate::ast::TypeExpr;
use crate::diag::Span;
use crate::types::{Type, TypeCtx};

pub(crate) type Error = (Span, String);

pub(crate) const MAX_ARRAY_LEN: i128 = 1 << 22;

#[derive(Clone, Debug)]
pub(crate) enum Value {
    Int(i128),
    /// The value and whether it is an `f32`.
    Float(f64, bool),
    Arr(Vec<Value>),
    Struct(Vec<Field>),
}

/// A struct field carries its own shape, so a write to it wraps like at run time.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub name: String,
    pub shape: Shape,
    pub value: Value,
}

/// One step into an aggregate.
pub(crate) enum Step {
    Index(i128),
    Field(String),
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Any,
    Bool,
    Int(Type),
    Float(bool),
    Arr(Box<Shape>, u64),
}

pub(crate) fn shape_of(t: &TypeExpr) -> Shape {
    match t {
        TypeExpr::Named(name, _) => match crate::sema::prim_type(name) {
            Some(Type::Bool) => Shape::Bool,
            Some(ty) if ty.is_concrete_int() => Shape::Int(ty),
            Some(ty) if ty.is_float() => Shape::Float(ty == Type::F32),
            _ => Shape::Any,
        },
        TypeExpr::Array { elem, len, .. } => Shape::Arr(Box::new(shape_of(elem)), *len),
        _ => Shape::Any,
    }
}

pub(crate) fn coerce(v: Value, shape: &Shape) -> Value {
    match (v, shape) {
        (Value::Int(x), Shape::Int(t)) => Value::Int(crate::sema::comptime_wrap(x, t)),
        (Value::Int(x), Shape::Bool) => Value::Int((x != 0) as i128),
        (Value::Arr(items), Shape::Arr(inner, _)) => {
            Value::Arr(items.into_iter().map(|it| coerce(it, inner)).collect())
        }
        (Value::Float(x, _), Shape::Float(single)) => crate::comptime_scalar::float(x, *single),
        (v, _) => v,
    }
}

pub(crate) fn to_int(v: Value, span: Span) -> Result<i128, Error> {
    let what = match v {
        Value::Int(x) => return Ok(x),
        Value::Float(..) => "a floating point value",
        Value::Arr(_) => "an array",
        Value::Struct(_) => "a struct",
    };
    Err((span, format!("comptime: {} cannot be used as a number here", what)))
}

fn no_step(step: &Step, span: Span) -> Error {
    let msg = match step {
        Step::Index(_) => "comptime: only an array can be indexed",
        Step::Field(_) => "comptime: only a struct has fields",
    };
    (span, msg.to_string())
}

fn position(cur: &Value, step: &Step, span: Span) -> Result<usize, Error> {
    match (cur, step) {
        (Value::Arr(items), Step::Index(i)) => usize::try_from(*i)
            .ok()
            .filter(|i| *i < items.len())
            .ok_or_else(|| out_of_range(*i, items.len(), span)),
        (Value::Struct(fields), Step::Field(name)) => fields
            .iter()
            .position(|f| f.name == *name)
            .ok_or_else(|| (span, format!("comptime: there is no field '{}'", name))),
        _ => Err(no_step(step, span)),
    }
}

pub(crate) fn follow<'v>(root: &'v Value, path: &[Step], span: Span) -> Result<&'v Value, Error> {
    let mut cur = root;
    for step in path {
        let at = position(cur, step, span)?;
        cur = match cur {
            Value::Arr(items) => &items[at],
            Value::Struct(fields) => &fields[at].value,
            _ => return Err(no_step(step, span)),
        };
    }
    Ok(cur)
}

/// The element at the end of `path` and the shape a value stored there takes.
pub(crate) fn follow_mut<'v>(
    root: &'v mut Value,
    mut shape: Shape,
    path: &[Step],
    span: Span,
) -> Result<(&'v mut Value, Shape), Error> {
    let mut cur = root;
    for step in path {
        let at = position(cur, step, span)?;
        cur = match cur {
            Value::Arr(items) => {
                shape = match shape {
                    Shape::Arr(inner, _) => *inner,
                    _ => Shape::Any,
                };
                &mut items[at]
            }
            Value::Struct(fields) => {
                shape = fields[at].shape.clone();
                &mut fields[at].value
            }
            _ => return Err(no_step(step, span)),
        };
    }
    Ok((cur, shape))
}

fn out_of_range(i: i128, len: usize, span: Span) -> Error {
    (span, format!("comptime: index {} is out of range for an array of {} elements", i, len))
}

pub(crate) fn encode(v: &Value, ty: &Type, tcx: &TypeCtx, span: Span, out: &mut Vec<u8>) -> Result<(), Error> {
    match (v, ty) {
        (Value::Arr(items), Type::Array(el, n)) => {
            if items.len() as u64 != *n {
                return Err((
                    span,
                    format!("the array has {} elements, the value has {}", n, items.len()),
                ));
            }
            items.iter().try_for_each(|it| encode(it, el, tcx, span, out))
        }
        (Value::Struct(given), Type::Struct(i)) => {
            let start = out.len();
            out.resize(start + tcx.size_of(ty) as usize, 0);
            for f in tcx.structs.get(*i).map(|d| d.fields.as_slice()).unwrap_or_default() {
                let Some(found) = given.iter().find(|g| g.name == f.name) else {
                    return Err((span, format!("comptime: the field '{}' has no value", f.name)));
                };
                let mut bytes = Vec::new();
                encode(&found.value, &f.ty, tcx, span, &mut bytes)?;
                let at = start + f.offset as usize;
                out[at..at + bytes.len()].copy_from_slice(&bytes);
            }
            Ok(())
        }
        (Value::Float(x, _), Type::F64) => {
            out.extend_from_slice(&x.to_bits().to_le_bytes());
            Ok(())
        }
        (Value::Float(x, _), Type::F32) => {
            out.extend_from_slice(&(*x as f32).to_bits().to_le_bytes());
            Ok(())
        }
        (Value::Int(x), t) if t.is_concrete_int() || *t == Type::Bool => {
            let wrapped = crate::sema::comptime_wrap(*x, t);
            let bytes = (wrapped as u128).to_le_bytes();
            out.extend_from_slice(&bytes[..(t.bits().max(8) / 8) as usize]);
            Ok(())
        }
        _ => Err((
            span,
            "a 'static' computed by a call must be made of numbers, bools, arrays and structs".to_string(),
        )),
    }
}
