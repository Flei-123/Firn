//! What a call does with the values around it: it ends views, keeps arguments
//! in places the caller can see and returns a view into some of them.

use super::flow::Flow;
use super::path::{arg_path, element_path, place_path, prefixes, root_of, ELEMENT};
use super::state::{Cause, Entry, Origin, State, Target};
use super::summary::parameter_of;
use super::views::unite;
use crate::ast::{Expr, ExprKind, UnOp};
use crate::types::Type;

/// How many references a path is followed through; chains can be cyclic.
const MAX_HOPS: usize = 4;
const VIEW_FNS: &[&str] = &["rt__buf_str", "rt__buf_data", "rt__buf_ptr"];
/// `Param::refk` of `inout T`.
const REF_INOUT: u8 = 2;
const VIEW_GENERIC_FNS: &[&str] = &["vec_ptr__", "vec_elem_ptr__"];

impl Flow<'_> {
    /// The function with a body in this program that the call reaches.
    fn target(&self, name: &str, args: &[Expr]) -> Option<String> {
        let full = crate::impls::call_target(self.ty.tcx, self.ty.fns, self.ty.tys, name, args)?;
        let known = self.funcs.get(full.as_str()).is_some_and(|f| f.foreign().is_none());
        known.then_some(full)
    }

    /// The objects an argument gives the callee access to.
    fn reached_by(&mut self, a: &Expr, st: &State) -> Vec<String> {
        match &a.kind {
            // A pointer made of a number reaches the storage, not the number.
            ExprKind::Cast(inner, _) if !self.points_into_storage(a, inner) => self.reached_by(inner, st),
            ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => match element_path(inner) {
                Some(p) => self.behind_pointer(&p, st),
                None => self.pointees(a, st),
            },
            _ if matches!(self.ty.of(a), Some(Type::Ptr { .. })) => self.pointees(a, st),
            _ => element_path(a).map(|p| self.owner_of(&p, st)).into_iter().collect(),
        }
    }

    /// Turns an origin of a summary (`#1.buf`) into one of this caller.
    fn instantiate(&mut self, o: &Origin, args: &[Expr], take: crate::diag::Span, st: &State) -> Vec<Origin> {
        let Some((n, rest)) = parameter_of(&o.owner) else { return vec![o.clone()] };
        let Some(a) = args.get(n) else { return Vec::new() };
        if o.target == Target::Value {
            return self.origins(a, st);
        }
        let reached: Vec<String> = self.reached_by(a, st).iter().map(|p| format!("{p}{rest}")).collect();
        if reached.is_empty() {
            let found = self.origins(a, st);
            // A temporary slice contains what its owner stores, not the owner's buffer.
            if o.target == Target::Content && self.ty.owns_buffer(a) {
                return self.elements_of(found, take, st);
            }
            return found;
        }
        let stored = rest.contains(ELEMENT);
        match o.target {
            Target::Content if stored => self.stored_in(&reached, take, st),
            Target::Content => self.contents(&reached, take, st),
            // A reference into container storage also sees what is stored there.
            Target::Place => {
                let kept = if stored { self.stored_in(&reached, take, st) } else { Vec::new() };
                let places = reached.into_iter().map(|p| Origin::new(p, Target::Place, take));
                unite(kept, places.collect())
            }
            _ => reached.iter().fold(Vec::new(), |acc, p| unite(acc, self.buffer_of(p, take, st))),
        }
    }

    /// Everything the arguments look into: for a callee whose body is unknown.
    fn all_arguments(&mut self, name: &str, args: &[Expr], take: crate::diag::Span, st: &State) -> Vec<Origin> {
        let mut out = if st.has_root(name) { self.read(name, false, st) } else { Vec::new() };
        for a in args {
            out = unite(out, self.origins(a, st));
            // Behind a reference the callee may also hand out a view into a buffer.
            let Some(Type::Ptr { inner, .. }) = self.ty.of(a) else { continue };
            let mut below = self.ty.buffer_paths(inner);
            below.push(String::new());
            for p in self.reached_by(a, st) {
                for b in &below {
                    out = unite(out, self.buffer_of(&format!("{p}{b}"), take, st));
                }
            }
        }
        out
    }

    /// The first argument's buffer, for the primitives that hand out a view.
    fn primitive_view(&mut self, e: &Expr, name: &str, args: &[Expr], st: &State) -> Option<Vec<Origin>> {
        let first = args.first()?;
        // A new buffer: only what the elements look into comes along.
        if self.ty.is_vec_copy(name, args) {
            let found = self.origins(first, st);
            return Some(self.elements_of(found, e.span, st));
        }
        let slice = self.ty.is_vec_slice(name, args);
        if slice || VIEW_FNS.contains(&name) || VIEW_GENERIC_FNS.iter().any(|p| name.starts_with(p)) {
            return Some(match arg_path(first) {
                Some(p) => self.buffer_of(&p, e.span, st),
                None => self.origins(first, st),
            });
        }
        if crate::impls::method_name(name) == Some("slice") && self.ty.is_str(first) {
            return Some(self.origins(first, st));
        }
        None
    }

    pub(super) fn call_result(&mut self, e: &Expr, name: &str, args: &[Expr], st: &State) -> Vec<Origin> {
        if let Some(v) = self.frame.values.get(&e.id) {
            return v.clone();
        }
        if let Some(found) = self.primitive_view(e, name, args, st) {
            return found;
        }
        // An address that a call hands out as a number needs `unsafe` to be read again.
        if !self.ty.expr_holds_view(e) {
            return Vec::new();
        }
        // `gc C { .. }`: the new object holds what its field values look into.
        if crate::gc::is_gc_construction(name) {
            return args.iter().fold(Vec::new(), |acc, a| unite(acc, self.origins(a, st)));
        }
        let Some(full) = self.target(name, args) else { return self.all_arguments(name, args, e.span, st) };
        let summary = self.summary(&full);
        let mut out = Vec::new();
        for o in &summary.result {
            let mut found = self.instantiate(o, args, e.span, st);
            for f in &mut found {
                f.take = e.span;
            }
            out = unite(out, found);
        }
        out
    }

    /// Arguments the callee keeps in something the caller can still see.
    fn keep(&mut self, e: &Expr, name: &str, args: &[Expr], st: &mut State) {
        let Some(full) = self.target(name, args) else { return };
        let summary = self.summary(&full);
        for (dst, src) in &summary.stores {
            let Some((n, rest)) = parameter_of(dst) else { continue };
            let Some(a) = args.get(n) else { continue };
            let mut found = self.instantiate(src, args, e.span, st);
            let reached = match place_path(a).filter(|_| !rest.is_empty() && self.ty.is_gc_handle(a)) {
                Some(handle) => self.object_behind(&handle, st),
                None => self.reached_by(a, st),
            };
            for p in reached {
                let name = self.name_of_owner(&format!("{p}{rest}"));
                for o in &mut found {
                    o.take = e.span;
                    st.entries.retain(|en| !(en.name == name && en.origin.owner == o.owner && en.origin.target == o.target));
                    st.add(&name, o.clone());
                }
            }
        }
    }

    /// `#0.items` back to the name the parameter has in this function.
    pub(super) fn name_of_owner(&self, owner: &str) -> String {
        match parameter_of(owner) {
            Some((n, rest)) => match self.frame.params.get(n) {
                Some(p) => format!("{p}{rest}"),
                None => owner.to_string(),
            },
            None => owner.to_string(),
        }
    }

    /// The receiver of an `inout self` method: lent out without being written so.
    fn implicit_inout<'e>(&self, name: &str, args: &'e [Expr]) -> Option<&'e Expr> {
        let receiver = args.first()?;
        let func = self.funcs.get(self.target(name, args)?.as_str())?;
        func.params.first().filter(|p| p.refk == REF_INOUT)?;
        match &receiver.kind {
            ExprKind::Unary(UnOp::InoutOf, _) => None,
            ExprKind::Unary(UnOp::AddrOf, inner) => Some(inner),
            _ if matches!(self.ty.of(receiver), Some(Type::Ptr { .. })) => None,
            _ => Some(receiver),
        }
    }

    fn lend(&mut self, name: &str, args: &[Expr], st: &mut State) {
        let mut lent: Vec<(&str, crate::diag::Span)> = Vec::new();
        for a in args {
            if let ExprKind::Unary(UnOp::InoutOf, inner) = &a.kind {
                lent.extend(super::path::place_root(inner).map(|(root, _)| (root, a.span)));
            }
        }
        if let Some(receiver) = self.implicit_inout(name, args) {
            lent.extend(super::path::place_root(receiver).map(|(root, _)| (root, args[0].span)));
        }
        for a in args {
            let ExprKind::Ident(q) = &a.kind else { continue };
            let pointed: Vec<_> = st.exact(q).cloned().collect();
            for en in pointed {
                if let Some((_, sp)) = lent.iter().find(|(r, _)| *r == root_of(&en.origin.owner)) {
                    self.report(super::report::pointer_beside_inout(&en, a.span, *sp));
                }
            }
        }
        if self.frame.deferred {
            return;
        }
        for (root, sp) in lent {
            let root = self.owner_of(root, st);
            // A parameter's own seed stands for the caller's value: nothing ends it.
            let lent_out = |e: &&mut Entry| {
                matches!(e.origin.target, Target::Place | Target::Buffer)
                    && root_of(&e.origin.owner) == root_of(&root)
            };
            for en in st.entries.iter_mut().filter(lent_out) {
                en.origin.dead = en.origin.dead.or(Some((sp, Cause::Inout)));
            }
        }
    }

    /// `let p = &b; rt.buf_free(p)` frees the buffer of `b`, and so does
    /// `h.p.v.push(x)` when `h.p` looks at another value.
    pub(super) fn behind_pointer(&self, path: &str, st: &State) -> Vec<String> {
        self.follow(path, st, MAX_HOPS)
    }

    fn follow(&self, path: &str, st: &State, hops: usize) -> Vec<String> {
        // The longest part of the path that is a reference decides where it leads.
        for prefix in prefixes(path) {
            let through: Vec<String> = st
                .exact(prefix)
                .filter(|e| e.origin.target == Target::Place && e.origin.owner != prefix)
                .map(|e| format!("{}{}", e.origin.owner, &path[prefix.len()..]))
                .collect();
            if !through.is_empty() && hops > 0 {
                return through.iter().flat_map(|p| self.follow(p, st, hops - 1)).collect();
            }
        }
        vec![self.owner_of(path, st)]
    }

    /// The paths a call frees, grows or moves away.
    pub(super) fn ends_of(&mut self, name: &str, args: &[Expr], st: &State) -> Vec<(String, Cause)> {
        let found = self.effects.of_call(name, args, &self.ty);
        let mut out = Vec::new();
        for (path, cause) in found {
            out.extend(self.behind_pointer(&path, st).into_iter().map(|p| (p, cause)));
        }
        out
    }

    pub(super) fn call(&mut self, e: &Expr, name: &str, args: &[Expr], st: &mut State) {
        if !st.entries.is_empty() {
            self.lend(name, args, st);
        }
        if self.frame.deferred {
            return;
        }
        if st.tracks_buffers() {
            for (path, cause) in self.ends_of(name, args, st) {
                st.end(&path, e.span, cause, false);
            }
        }
        self.keep(e, name, args, st);
    }

    /// The entry name of the elements of the container at `path`.
    pub(super) fn element_name(path: &str) -> String {
        format!("{path}{ELEMENT}")
    }
}
