//! `let` and assignment: the written value takes its owners along, part by part
//! where the value is built on the spot.

use super::flow::Flow;
use super::path::{covers, place_path, ELEMENT};
use super::state::{Cause, Origin, State, Target};
use super::views::unite;
use crate::ast::{Expr, ExprKind, UnOp};
use crate::diag::Span;
use crate::types::Type;

/// Is `value` a `gc C { .. }`, possibly behind `try` or `catch`?
fn builds_object(value: &Expr) -> bool {
    let ExprKind::Call(callee, args, _) = &value.kind else { return false };
    if crate::errors::is_result_call(callee) {
        return args.first().is_some_and(builds_object);
    }
    crate::gc::is_gc_construction(callee)
}

impl Flow<'_> {
    pub(super) fn declare(&mut self, name: &str, value: &Expr) {
        let dropped = self.ty.of(value).is_some_and(|t| self.ty.is_dropped(t));
        self.frame.locals.insert(name.to_string(), dropped);
    }

    /// The entries a value gives to the name `name` and its parts.
    fn parts(&mut self, name: &str, value: &Expr, st: &State, out: &mut Vec<(String, Origin)>) {
        self.contained(name, value, st, out);
        let known = out.iter().any(|(at, o)| at == name && o.target == Target::Object);
        if let Some(object) = self.new_object(value, known) {
            out.push((name.to_string(), object));
        }
    }

    fn contained(&mut self, name: &str, value: &Expr, st: &State, out: &mut Vec<(String, Origin)>) {
        match &value.kind {
            ExprKind::StructLit(_, fields, _) if !self.ty.is_str(value) => {
                for (field, v, _) in fields {
                    if !self.ty.is_handover(value, field, v) {
                        self.parts(&format!("{name}.{field}"), v, st, out);
                    }
                }
            }
            // `gc C { .. }`, also below `try` / `catch`: every field keeps its own owners.
            ExprKind::Call(callee, args, _) if builds_object(value) => {
                let gc_literal = !crate::errors::is_result_call(callee);
                for a in args {
                    match &a.kind {
                        ExprKind::StructLit(_, fields, _) if gc_literal => {
                            fields.iter().for_each(|(field, v, _)| self.parts(&format!("{name}.{field}"), v, st, out))
                        }
                        _ => self.parts(name, a, st, out),
                    }
                }
            }
            ExprKind::ArrayLit(items) => {
                for v in items {
                    self.parts(&format!("{name}{ELEMENT}"), v, st, out);
                }
            }
            // What is loaded through a pointer is what is stored there (`origins`), not
            // a part of the pointer; a number read that way is no address at all.
            _ => match place_path(value).filter(|_| {
                !self.ty.is_length_read(value) && !self.through_pointer(value)
            }) {
                Some(source) if self.ty.expr_holds_address(value) => self.copied(name, &source, st, out),
                _ => {
                    let origins = self.origins(value, st);
                    let at = self.slot(name, value);
                    out.extend(origins.into_iter().map(|o| (at.clone(), o)));
                }
            },
        }
    }

    /// What a returned container holds belongs to its elements, not to its own buffer.
    fn slot(&self, name: &str, value: &Expr) -> String {
        if matches!(value.kind, ExprKind::Call(..)) && self.ty.elements_hold_views(value) {
            Self::element_name(name)
        } else {
            name.to_string()
        }
    }

    /// A copy of a place keeps which part looks where.
    fn copied(&mut self, name: &str, source: &str, st: &State, out: &mut Vec<(String, Origin)>) {
        for en in st.within(source) {
            out.push((format!("{name}{}", &en.name[source.len()..]), en.origin.clone()));
        }
        // A part of a larger view looks where the whole looks.
        let whole = st.entries.iter().filter(|en| {
            en.name != source && en.origin.target != Target::Object && covers(&en.name, source)
        });
        for en in whole {
            let mut o = en.origin.clone();
            if o.symbolic() {
                o.owner.push_str(&source[en.name.len()..]);
                o.target = Target::Content;
            }
            out.push((name.to_string(), o));
        }
    }

    pub(super) fn bind(&mut self, name: &str, value: &Expr, st: &mut State) {
        self.rebind(name, value, None, st)
    }

    /// `dropped_at`: where the old value of `name` is destroyed by this write.
    fn rebind(&mut self, name: &str, value: &Expr, dropped_at: Option<Span>, st: &mut State) {
        let mut found = Vec::new();
        // An address kept as a number in a `static` is unsafe's business, like
        // one written through a pointer.
        if !(self.statics.contains(name) && self.ty.of(value).is_some_and(Type::is_int)) {
            self.parts(name, value, st, &mut found);
        }
        st.forget(name);
        if let Some(at) = dropped_at {
            st.end(name, at, Cause::Freed, false);
        }
        st.owner_replaced(name);
        for (at, o) in found {
            st.add(&at, o);
        }
    }

    /// The names a write through `target` can reach, and whether it replaces
    /// the whole value there.
    fn places(&mut self, target: &Expr, st: &State) -> (Vec<String>, bool) {
        let through = |me: &mut Self, p: &Expr| -> Vec<String> {
            me.pointees(p, st).iter().map(|o| me.name_of_owner(o)).collect()
        };
        match &target.kind {
            ExprKind::Ident(n) => (vec![n.clone()], true),
            ExprKind::Unary(UnOp::Deref, p) => (through(self, p), false),
            ExprKind::Field(b, f, _) => {
                // A field of a `Gc` handle keeps the handle's name; aliases rule out replacing.
                let handle = self.ty.is_gc_handle(b);
                let pointer = !handle && matches!(self.ty.of(b), Some(Type::Ptr { .. }));
                let (mut bases, strong) = if pointer { (through(self, b), false) } else { self.places(b, st) };
                if handle {
                    let others: Vec<String> = bases.iter().flat_map(|p| self.other_handles(p, st)).collect();
                    bases.extend(others);
                }
                let strong = strong && !handle;
                (bases.into_iter().map(|p| format!("{p}.{f}")).collect(), strong)
            }
            ExprKind::Index(b, _) => {
                if matches!(self.ty.of(b), Some(Type::Ptr { .. })) {
                    return (through(self, b), false);
                }
                let (bases, _) = self.places(b, st);
                (bases.into_iter().map(|p| Self::element_name(&p)).collect(), false)
            }
            ExprKind::Cast(inner, _) => self.places(inner, st),
            _ => (Vec::new(), false),
        }
    }

    /// Does the place `target` lead out of the locals of this function through a pointer?
    fn through_pointer(&self, target: &Expr) -> bool {
        match &target.kind {
            ExprKind::Unary(UnOp::Deref, _) => true,
            ExprKind::Field(b, ..) | ExprKind::Index(b, _) => {
                matches!(self.ty.of(b), Some(Type::Ptr { .. })) || self.through_pointer(b)
            }
            ExprKind::Cast(inner, _) => self.through_pointer(inner),
            _ => false,
        }
    }

    pub(super) fn assign(&mut self, target: &Expr, value: &Expr, st: &mut State) {
        self.expr(value, st);
        // Writing over a value with a `drop` destroys it and what it owns.
        let dropped_at = self.ty.of(target).filter(|t| self.ty.is_dropped(t)).map(|_| target.span);
        if let ExprKind::Ident(n) = &target.kind {
            return self.rebind(n, value, dropped_at, st);
        }
        // Overwriting a stale field is fine; only what leads there is read.
        match &target.kind {
            ExprKind::Field(b, ..) if self.ty.is_gc_handle(b) || !matches!(self.ty.of(b), Some(Type::Ptr { .. })) => {}
            ExprKind::Field(b, ..) | ExprKind::Unary(UnOp::Deref, b) => self.expr(b, st),
            _ => self.expr(target, st),
        }
        let handed_over = matches!(&target.kind, ExprKind::Field(b, f, _) if self.ty.is_handover(b, f, value));
        // Behind a pointer only what safe code may read is followed: raw pointers and
        // addresses in integers are answered for with `unsafe`. Following them
        // too multiplies without end in pointer-rich programs.
        let hidden = !self.ty.expr_holds_safe_view(value) && !self.ty.is_tracked_handle(value);
        let untracked = handed_over || (self.through_pointer(target) && hidden);
        let mut found = if untracked { Vec::new() } else { self.origins(value, st) };
        let known = found.iter().any(|o| o.target == Target::Object);
        found.extend(self.new_object(value, known));
        let (names, strong) = self.places(target, st);
        let single = names.len() == 1;
        for name in names {
            if strong && single {
                st.forget(&name);
            }
            let found = unite(Vec::new(), found.clone());
            for mut o in found {
                o.take = value.span;
                st.add(&name, o);
            }
        }
        if let Some(path) = place_path(target) {
            let owner = self.owner_of(&path, st);
            if let Some(at) = dropped_at {
                st.end(&owner, at, Cause::Freed, false);
            }
            st.owner_replaced(&owner);
        }
    }
}
