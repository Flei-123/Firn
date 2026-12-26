// SPDX-License-Identifier: MPL-2.0
//! `f"{e}"` of an error value: the compiler describes the type in a constant
//! text and `std.io.fmt_shape` walks the value along it (lib/std/shape.fi,
//! where the grammar of the description stands).

use super::error_set_of;
use crate::ast::Expr;
use crate::diag::Span;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

/// Last segment of the builder step that shows a described value.
pub(crate) const STEP: &str = "fmt_shape";

/// Only error values show themselves; other types need `derive(Debug)`.
pub(crate) fn is_showable(t: &Type) -> bool {
    error_set_of(t).is_some()
}

/// `// HOOK fehlerunionen` in `sema::call`: the step takes the value by
/// address and the lowering adds the description, so only the builder is
/// checked against the signature.
pub(crate) fn check_call(ck: &mut Checker, name: &str, args: &[Expr], span: Span) -> Option<Type> {
    if !name.ends_with(STEP) {
        return None;
    }
    let Some(sig) = ck.fns.get(name).cloned() else {
        ck.dg
            .error(span, "an error value can only be shown with the module 'std.io'");
        return Some(Type::Error);
    };
    ck.check_argument(name, 1, &args[0], sig.params.first()?);
    Some(sig.ret)
}

/// The description of `t`.
pub(crate) fn describe(tcx: &TypeCtx, t: &Type) -> String {
    match t {
        Type::Bool => "b".to_string(),
        Type::F32 | Type::F64 => format!("f{}", tcx.size_of(t)),
        _ if t.is_concrete_int() => {
            let kind = if t.is_signed() { 'i' } else { 'u' };
            format!("{}{}", kind, tcx.size_of(t))
        }
        _ if crate::strtype::is_str_like(t) => "s".to_string(),
        Type::Struct(idx) => describe_struct(tcx, t, *idx),
        _ => "?".to_string(),
    }
}

fn describe_struct(tcx: &TypeCtx, t: &Type, idx: usize) -> String {
    if let Some(def) = crate::sema_match::enum_by_struct(idx) {
        let variants: String = def
            .variants
            .iter()
            .map(|v| {
                let fields: String = v
                    .fields
                    .iter()
                    .zip(&v.offsets)
                    .map(|(ty, off)| format!("{}@{},", off, describe(tcx, ty)))
                    .collect();
                format!("{}:{}({});", v.tag, v.name, fields)
            })
            .collect();
        return format!("e{{{}|{}}}", short_name(&def.name), variants);
    }
    let Some(sd) = tcx.structs.get(idx) else { return "?".to_string() };
    if crate::value_eq::tuple_fields(tcx, t).is_some() {
        let fields: String = sd
            .fields
            .iter()
            .map(|f| format!("{}@{},", f.offset, describe(tcx, &f.ty)))
            .collect();
        return format!("p{{{}}}", fields);
    }
    let fields: String = sd
        .fields
        .iter()
        .map(|f| format!("{}={}@{},", f.offset, f.name, describe(tcx, &f.ty)))
        .collect();
    format!("t{{{}|{}}}", short_name(&sd.name), fields)
}

/// The name without the module prefix of the compiler (`geo__Point`).
fn short_name(name: &str) -> &str {
    name.rsplit("__").next().unwrap_or(name)
}
