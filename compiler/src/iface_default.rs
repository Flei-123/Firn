// SPDX-License-Identifier: MPL-2.0
//! Default methods: the body written in the interface becomes a method of every type that
//! implements it without declaring its own. `Self` is a type parameter of that body.

use crate::ast::{FnDecl, Program, TypeExpr};
use crate::fx::{HashMap, HashSet};
use crate::iface::{self, DefaultMethod, SELF_TYPE};
use crate::impls;
use crate::mono;
use crate::parser::Parser;
use crate::sema_generic::{self, TyParam};

pub(crate) fn add_defaults(
    p: &mut Parser,
    prog: &mut Program,
    iface_name: &str,
    ty: &str,
    defined: &HashSet<String>,
) {
    let self_name = if crate::gc::is_class(ty) {
        format!("gc {}", ty)
    } else {
        ty.to_string()
    };
    for default in iface::default_methods(iface_name) {
        let name = impls::fn_name(ty, &default.method);
        if defined.contains(&name) {
            continue;
        }
        let decl = specialize(p, &default, &name, &self_name, &default.own);
        if default.own.is_empty() {
            prog.funcs.push(decl);
        } else {
            crate::generic_method::register(p, ty, Vec::new(), default.own, decl);
        }
    }
}

/// The same for `impl I for Box[T]`: the copies are templates of `Box`.
pub(crate) fn add_generic_defaults(
    p: &mut Parser,
    iface_name: &str,
    base: &str,
    self_ty: &str,
    params: &[TyParam],
    defined: &HashSet<String>,
) {
    for default in iface::default_methods(iface_name) {
        let name = impls::fn_name(base, &default.method);
        if defined.contains(&name) {
            continue;
        }
        let open: Vec<TyParam> = params.iter().chain(&default.own).cloned().collect();
        let decl = specialize(p, &default, &name, self_ty, &open);
        if default.own.is_empty() {
            crate::impl_generic::register(p, base, params, decl);
        } else {
            crate::generic_method::register(p, base, params.to_vec(), default.own, decl);
        }
    }
}

/// Binds `Self` in the whole declaration. Instances that still mention a type parameter
/// (`open`: of the method or of the `impl` block) stay templates; all others are recorded for monomorphization.
fn specialize(p: &mut Parser, default: &DefaultMethod, name: &str, self_name: &str, open: &[TyParam]) -> FnDecl {
    let mut map: HashMap<String, TypeExpr> = HashMap::default();
    map.insert(SELF_TYPE.to_string(), TypeExpr::Named(self_name.to_string(), default.decl.span));
    let mut queue = Vec::new();
    let decl = mono::substitute_fn(&default.decl, name, &map, &mut queue, &mut p.next_id);
    for (mangled, mut inst) in queue {
        inst.is_abstract = open
            .iter()
            .any(|o| inst.args.iter().any(|a| crate::generic_method::mentions(a, &o.name)));
        sema_generic::record_inst(&mangled, inst);
    }
    decl
}
