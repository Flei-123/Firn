//! Generic containers that keep their values in raw memory (`Map`, `Set`, `Arc`,
//! `Deque`, ...). No field type shows what they hold, so two rules stand in:
//! a generic instance holds what its type arguments can hold, and a pointer that
//! such a container's code makes out of a number points into its storage.

use super::flow::Flow;
use super::path::ELEMENT;
use super::state::{Origin, State, Target};
use super::types::Types;
use super::views::unite;
use crate::ast::Expr;
use crate::diag::Span;
use crate::types::{StructDef, Type};

/// The storage of a container that the function under check is still building.
const FRESH: &str = "@raw";

impl Types<'_> {
    /// The type arguments of a generic struct instance.
    pub(super) fn type_args(&self, s: &StructDef) -> Vec<Type> {
        let Some(inst) = crate::sema_generic::instantiation(&s.name) else { return Vec::new() };
        inst.args.iter().filter_map(|a| self.ck.resolve_ty_quiet_pub(a)).collect()
    }

    /// A generic instance, or a pointer to one, that can hold safe views.
    fn is_view_container(&self, t: &Type) -> bool {
        self.struct_def(t).is_some_and(|s| self.type_args(s).iter().any(|a| self.holds_safe_view(a)))
    }

    /// The storage a function body can reach through pointers made of numbers:
    /// that of its container parameters and of a container it returns. A value
    /// whose type is an element of one of these (`Arc[Vec[str]].new(v)`) is
    /// content, not storage.
    pub(super) fn raw_roots(&self, params: &[Type], ret: &Type) -> Vec<String> {
        let named = params.iter().enumerate().map(|(i, t)| (format!("#{i}{ELEMENT}"), t));
        let containers: Vec<(String, &Type)> = named
            .chain(std::iter::once((format!("{FRESH}{ELEMENT}"), ret)))
            .filter(|(_, t)| self.is_view_container(t))
            .collect();
        let elements: Vec<Type> =
            containers.iter().filter_map(|(_, t)| self.struct_def(t)).flat_map(|s| self.type_args(s)).collect();
        containers.into_iter().filter(|(_, t)| !elements.contains(t)).map(|(root, _)| root).collect()
    }

    /// The struct behind `t`, through one pointer.
    fn struct_def(&self, t: &Type) -> Option<&StructDef> {
        let t = match t {
            Type::Ptr { inner, .. } => &**inner,
            t => t,
        };
        let Type::Struct(i) = t else { return None };
        self.tcx.structs.get(*i)
    }

    /// `address as *mut T`, with `address` a number.
    fn is_pointer_from_number(&self, cast: &Expr, inner: &Expr) -> bool {
        matches!(self.of(cast), Some(Type::Ptr { reference: false, .. }))
            && matches!(self.of(inner), Some(Type::U64 | Type::Usize | Type::I64 | Type::Isize))
    }
}

impl Flow<'_> {
    pub(super) fn points_into_storage(&self, cast: &Expr, inner: &Expr) -> bool {
        !self.frame.raw.is_empty() && self.ty.is_pointer_from_number(cast, inner)
    }

    /// `found`, plus the container storage if the cast makes a pointer of a number.
    pub(super) fn cast_origins(&self, cast: &Expr, inner: &Expr, found: Vec<Origin>) -> Vec<Origin> {
        if !self.points_into_storage(cast, inner) {
            return found;
        }
        let storage = self.frame.raw.iter().map(|r| Origin::new(r.clone(), Target::Place, cast.span));
        unite(found, storage.collect())
    }

    /// What container storage at `paths` holds. The holder may be a value that
    /// only refers to the container (an iterator): then look in its storage.
    pub(super) fn stored_in(&self, paths: &[String], take: Span, st: &State) -> Vec<Origin> {
        // A field of the holder may itself point somewhere else (`it.map`).
        let mut all = paths.to_vec();
        all.extend(paths.iter().flat_map(|p| self.behind_pointer(p, st)));
        let found = self.contents(&all, take, st);
        let referred: Vec<String> = found
            .iter()
            .filter(|o| o.target == Target::Place)
            .map(|o| format!("{}{ELEMENT}", o.owner))
            .collect();
        unite(found, self.contents(&referred, take, st))
    }

    /// A handle built from raw words holds what the storage behind it holds.
    pub(super) fn handle_origins(&self, lit: &Expr, take: Span, st: &State) -> Vec<Origin> {
        if self.frame.raw.is_empty() || !self.ty.of(lit).is_some_and(|t| self.ty.is_view_container(t)) {
            return Vec::new();
        }
        self.contents(&self.frame.raw, take, st)
    }
}
