//! Collector objects: a handle looks into its object, so what is written through
//! one handle shows through every other handle of the same object.

use super::flow::Flow;
use super::state::{Origin, State, Target};
use crate::ast::Expr;

impl Flow<'_> {
    /// The object a handle value refers to, when nothing it was made from names
    /// one yet: a `gc` literal or the result of a call.
    pub(super) fn new_object(&self, value: &Expr, known: bool) -> Option<Origin> {
        if known || !self.ty.is_tracked_handle(value) {
            return None;
        }
        Some(Origin::new(format!("gc@{}", value.id), Target::Object, value.span))
    }

    /// The names a helper writes to when it stores into the object of `handle`.
    pub(super) fn object_behind(&self, handle: &str, st: &State) -> Vec<String> {
        let mut out = vec![self.owner_of(handle, st)];
        out.extend(self.other_handles(handle, st));
        out
    }

    /// The other names that hold the collector object `base` holds. A parameter
    /// stands for its object by its symbolic owner.
    pub(super) fn other_handles(&self, base: &str, st: &State) -> Vec<String> {
        let is_identity = |o: &Origin| match o.target {
            Target::Object => true,
            Target::Value | Target::Content => o.symbolic(),
            Target::Place | Target::Buffer => false,
        };
        let ids: Vec<Origin> = self.read_exact(base, st).into_iter().filter(is_identity).collect();
        let mut out: Vec<String> = Vec::new();
        for id in &ids {
            let holders = st.entries.iter().filter(|e| is_identity(&e.origin) && e.origin.owner == id.owner);
            let param = id.symbolic().then(|| self.name_of_owner(&id.owner));
            for name in holders.map(|e| e.name.clone()).chain(param) {
                if name != base && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }
}
