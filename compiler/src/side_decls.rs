// SPDX-License-Identifier: MPL-2.0
//! Declarations the parser keeps in registries instead of the `Program`:
//! enums, generic enums, interfaces and `gc class`es. The module renamer has to
//! see them too, or the types they name are unknown once their file is imported.

use crate::ast::{FnDecl, TypeExpr};

pub(crate) trait DeclVisitor {
    fn ty(&mut self, t: &mut TypeExpr);
    fn func(&mut self, decl: &mut FnDecl);
}

/// Is `func` a method of one of `enums`? An enum keeps its (already unique)
/// name, so its methods must keep theirs.
pub(crate) fn is_method_of(func: &str, enums: &[String]) -> bool {
    enums.iter().any(|e| func.strip_prefix(e.as_str()).is_some_and(|rest| rest.starts_with(crate::impls::SEP)))
}

/// Shows every side declaration of file `file` to `v`.
pub(crate) fn visit_file(file: u32, v: &mut dyn DeclVisitor) {
    crate::sema_match::visit_decls(file, v);
    crate::generic_enum::visit_decls(file, v);
    crate::iface::visit_decls(file, v);
    crate::gc::visit_decls(file, v);
    crate::assoc::visit_decls(file, v);
}
