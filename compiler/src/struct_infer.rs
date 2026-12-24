// SPDX-License-Identifier: MPL-2.0
//! `Pair { first: 1, second: "x" }`: the type arguments of a generic struct literal come
//! from the expected type, else from the field values (same order of evidence as a call:
//! strong types first, then literal defaults).

use crate::ast::TypeExpr;
use crate::diag::Span;
use crate::fx::HashMap;
use crate::sema_generic::{self, Instantiation};

/// (strong, weak) type of the value written for one field.
pub(crate) type FieldEvidence<'a> = (&'a str, Option<TypeExpr>, Option<TypeExpr>);

/// The instance behind the literal of the generic struct `base`, recorded for expansion;
/// `None` if a parameter stays open.
pub(crate) fn infer(
    base: &str,
    fields: &[FieldEvidence],
    expected: Option<&TypeExpr>,
    at: Span,
) -> Option<String> {
    if let Some(name) = expected.and_then(|t| instance_of(t, base)) {
        return Some(name);
    }
    let tpl = sema_generic::struct_template(base)?;
    let mut map: HashMap<String, TypeExpr> = HashMap::default();
    for weak_round in [false, true] {
        for (name, strong, weak) in fields {
            let declared = tpl.decl.fields.iter().find(|f| f.0 == *name);
            let found = if weak_round { weak } else { strong };
            if let (Some(field), Some(found)) = (declared, found) {
                sema_generic::unify_into(&tpl.params, &field.1, found, &mut map);
            }
        }
    }
    let args = sema_generic::collect_args(&tpl.params, &map)?;
    let mangled = sema_generic::mangle(base, &args);
    let inst = Instantiation { base: base.to_string(), args, span: at, is_abstract: false, is_fn: false };
    sema_generic::record_inst(&mangled, inst);
    Some(mangled)
}

fn instance_of(expected: &TypeExpr, base: &str) -> Option<String> {
    let TypeExpr::Named(name, _) = expected else { return None };
    sema_generic::instantiation(name).filter(|i| i.base == base).map(|_| name.clone())
}

/// The field types of the instance `mangled`, for the values of its literal.
pub(crate) fn field_types(mangled: &str) -> HashMap<String, TypeExpr> {
    let Some(inst) = sema_generic::instantiation(mangled) else { return HashMap::default() };
    let Some(tpl) = sema_generic::struct_template(&inst.base) else { return HashMap::default() };
    let map: HashMap<String, TypeExpr> =
        tpl.params.iter().map(|p| p.name.clone()).zip(inst.args.iter().cloned()).collect();
    tpl.decl.fields.iter().map(|f| (f.0.clone(), crate::mono::subst_for_infer(&f.1, &map))).collect()
}
