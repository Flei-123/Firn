//! Which owners the value of an expression looks into.

use super::flow::Flow;
use super::path::{arg_path, covers, element_path, place_path, root_of, ELEMENT};
use super::state::{Origin, State, Target};
use super::summary::parameter_of;
use crate::ast::{BinOp, Expr, ExprKind, LambdaDecl, UnOp};
use crate::diag::Span;
use crate::refparam::walk_exprs;
use crate::types::Type;

const POINTER_FIELDS: &[&str] = &["ptr", "p"];

/// Each owner once; the first one found names the take position.
pub(super) fn unite(mut into: Vec<Origin>, more: Vec<Origin>) -> Vec<Origin> {
    for o in more {
        if !into.iter().any(|a| a.owner == o.owner && a.target == o.target) {
            into.push(o);
        }
    }
    into
}

impl Flow<'_> {
    /// The owner name of a path: what a parameter leads to is named by its number.
    pub(super) fn owner_of(&self, path: &str, st: &State) -> String {
        let root = root_of(path);
        let seed = st.exact(root).find(|e| e.origin.target == Target::Value && e.origin.symbolic());
        match seed {
            Some(en) => format!("{}{}", en.origin.owner, &path[root.len()..]),
            None => path.to_string(),
        }
    }

    /// What the value stored at `path` looks into: itself, its parts and, for a
    /// view, the aggregate it is a part of.
    pub(super) fn read(&self, path: &str, holds_view: bool, st: &State) -> Vec<Origin> {
        self.read_parts(path, holds_view, true, st)
    }

    /// What the value of `e`, stored at `path`, looks into. What lies below the
    /// name of a pointer is stored in the object it points at: that is no target
    /// of the pointer, and taking it for one invents paths that nest without end.
    fn value_at(&self, e: &Expr, path: &str, holds_view: bool, st: &State) -> Vec<Origin> {
        // A `Gc` handle stands for its whole object.
        let is_pointer = matches!(self.ty.of(e), Some(Type::Ptr { .. })) && !self.ty.is_gc_handle(e);
        self.read_parts(path, holds_view, !is_pointer, st)
    }

    /// The value at `path` itself, without what is stored below it.
    pub(super) fn read_exact(&self, path: &str, st: &State) -> Vec<Origin> {
        self.read_parts(path, true, false, st)
    }

    fn read_parts(&self, path: &str, holds_view: bool, with_parts: bool, st: &State) -> Vec<Origin> {
        let mut out = Vec::new();
        for en in &st.entries {
            if en.name == path || (with_parts && covers(path, &en.name)) {
                out = unite(out, vec![en.origin.clone()]);
            } else if holds_view && en.origin.target != Target::Object && covers(&en.name, path) {
                let mut o = en.origin.clone();
                if o.symbolic() {
                    o.owner.push_str(&path[en.name.len()..]);
                    o.target = Target::Content;
                }
                out = unite(out, vec![o]);
            }
        }
        out
    }

    fn is_pointer_param(&self, owner: &str) -> bool {
        parameter_of(owner).is_some_and(|(n, rest)| rest.is_empty() && self.frame.pointer.get(n) == Some(&true))
    }

    /// The objects a pointer value points at, as paths.
    pub(super) fn pointees(&mut self, e: &Expr, st: &State) -> Vec<String> {
        let found = self.origins(e, st);
        found
            .into_iter()
            .filter(|o| o.target != Target::Object)
            .map(|o| match o.target {
                Target::Buffer => format!("{}{ELEMENT}", o.owner),
                _ => o.owner,
            })
            .collect()
    }

    /// What is stored in the objects at `paths`.
    pub(super) fn contents(&self, paths: &[String], take: Span, st: &State) -> Vec<Origin> {
        let mut out = Vec::new();
        for p in paths {
            let found = if p.starts_with('#') {
                vec![Origin::new(p.clone(), Target::Content, take)]
            } else {
                self.read(p, true, st)
            };
            out = unite(out, found);
        }
        out
    }

    /// A view into the buffer that the place at `path` owns.
    pub(super) fn buffer_of(&self, path: &str, take: Span, st: &State) -> Vec<Origin> {
        let mut through: Vec<Origin> = Vec::new();
        let mut views: Vec<Origin> = Vec::new();
        for en in st.exact(path) {
            match en.origin.target {
                // `let p = &b`: the buffer belongs to `b`, not to `p`.
                Target::Place => through.push(Origin::new(en.origin.owner.clone(), Target::Buffer, take)),
                Target::Value if en.origin.symbolic() => {
                    through.push(Origin::new(en.origin.owner.clone(), Target::Buffer, take));
                    // A by-value parameter may itself be a view; behind a pointer only
                    // the object's buffer is meant.
                    if !self.is_pointer_param(&en.origin.owner) {
                        views.push(en.origin.clone());
                    }
                }
                _ => views.push(en.origin.clone()),
            }
        }
        if through.is_empty() && views.is_empty() {
            through.push(Origin::new(self.owner_of(path, st), Target::Buffer, take));
        }
        unite(through, views)
    }

    /// What `&inner` looks into.
    pub(super) fn address(&mut self, inner: &Expr, take: Span, st: &State) -> Vec<Origin> {
        match &inner.kind {
            ExprKind::Ident(n) => {
                let mut out = vec![Origin::new(self.owner_of(n, st), Target::Place, take)];
                // `&s` of a view `s` leads into the buffer as well (`&v[a..b]`
                // is `let s = v[a..b]` and `&s`).
                if self.ty.is_struct(inner) {
                    let behind = st.exact(n).filter(|e| e.origin.target == Target::Buffer);
                    out = unite(out, behind.map(|e| e.origin.clone()).collect());
                }
                out
            }
            ExprKind::Field(b, f, _) => self.field_address(b, f, take, st),
            ExprKind::Index(b, _) if self.ty.owns_buffer(b) => match arg_path(b) {
                Some(p) => self.buffer_of(&p, take, st),
                None => self.origins(b, st),
            },
            ExprKind::Index(b, _) => match self.ty.of(b) {
                Some(Type::Array(..)) => self.address(b, take, st),
                _ => self.origins(b, st),
            },
            ExprKind::Unary(UnOp::Deref, b) => self.origins(b, st),
            _ => Vec::new(),
        }
    }

    /// `(*p).f` is a part of what `p` points at, the same place as `p.f`: the
    /// pointer such a field is reached through.
    fn pointer_base<'e>(&self, base: &'e Expr) -> Option<&'e Expr> {
        match &base.kind {
            ExprKind::Unary(UnOp::Deref, p) => Some(p),
            _ if matches!(self.ty.of(base), Some(Type::Ptr { .. })) => Some(base),
            _ => None,
        }
    }

    fn field_address(&mut self, base: &Expr, field: &str, take: Span, st: &State) -> Vec<Origin> {
        let pointer = self.pointer_base(base);
        let through_pointer = pointer.is_some();
        let mut found = match pointer {
            Some(p) => self.origins(p, st),
            None => self.address(base, take, st),
        };
        for o in &mut found {
            if o.target == Target::Place || (through_pointer && o.target == Target::Value) {
                o.owner = format!("{}.{field}", o.owner);
                o.target = Target::Place;
                o.take = take;
            }
        }
        found
    }

    fn field(&mut self, e: &Expr, base: &Expr, field: &str, st: &State) -> Vec<Origin> {
        if POINTER_FIELDS.contains(&field) && self.ty.owns_buffer(base) {
            return match arg_path(base) {
                Some(p) => self.buffer_of(&p, e.span, st),
                None => self.origins(base, st),
            };
        }
        if POINTER_FIELDS.contains(&field) && self.ty.is_str(base) {
            return self.origins(base, st);
        }
        if !self.ty.expr_holds_address(e) || self.ty.is_length_read(e) {
            return Vec::new();
        }
        let holds_view = self.ty.expr_holds_view(e);
        // Loading through a pointer copies what is stored there; the value does
        // not look into the buffer the pointer itself points into.
        if let Some(pointer) = self.pointer_base(base).filter(|_| !self.ty.is_gc_handle(base)) {
            if !holds_view {
                return Vec::new();
            }
            let paths: Vec<String> = self.pointees(pointer, st).iter().map(|p| format!("{p}.{field}")).collect();
            return self.contents(&paths, e.span, st);
        }
        match place_path(e) {
            Some(p) => self.value_at(e, &p, holds_view, st),
            None => self.origins(base, st),
        }
    }

    fn element(&mut self, e: &Expr, base: &Expr, st: &State) -> Vec<Origin> {
        if !self.ty.expr_holds_view(e) {
            return Vec::new();
        }
        if matches!(self.ty.of(base), Some(Type::Ptr { .. })) {
            let paths = self.pointees(base, st);
            return self.contents(&paths, e.span, st);
        }
        let owns = self.ty.owns_buffer(base);
        // `v[0][1]`: the inner container is "some element" of the outer one.
        match element_path(base) {
            Some(p) if owns => self.stored_elements(&p, e.span, st),
            Some(p) => self.read(&p, true, st),
            None => {
                let found = self.origins(base, st);
                if owns {
                    self.elements_of(found, e.span, st)
                } else {
                    found
                }
            }
        }
    }

    /// What the elements of the container at `path` look into: what was stored
    /// in them, and for a slice what the sliced container stores.
    fn stored_elements(&mut self, path: &str, take: Span, st: &State) -> Vec<Origin> {
        let inside = format!("{path}{ELEMENT}");
        let mut out = Vec::new();
        let mut views = Vec::new();
        for en in &st.entries {
            if covers(&inside, &en.name) {
                out = unite(out, vec![en.origin.clone()]);
            } else if en.name == path {
                views.push(en.origin.clone());
            } else if covers(&en.name, path) {
                let mut o = en.origin.clone();
                if o.symbolic() {
                    o.owner.push_str(&inside[en.name.len()..]);
                    o.target = Target::Content;
                }
                out = unite(out, vec![o]);
            }
        }
        let mut viewed = self.elements_of(views.clone(), take, st);
        // An element that is itself a container holds what it was given flat.
        if viewed.is_empty() && path.contains(ELEMENT) {
            viewed = views;
        }
        unite(out, viewed)
    }

    /// A slice holds `found`; its elements are copies of what the owner stores.
    pub(super) fn elements_of(&mut self, found: Vec<Origin>, take: Span, st: &State) -> Vec<Origin> {
        let mut out = Vec::new();
        for o in found {
            let more = match o.target {
                Target::Buffer => self.contents(&[format!("{}{ELEMENT}", o.owner)], take, st),
                Target::Value if o.symbolic() => {
                    vec![Origin::new(format!("{}{ELEMENT}", o.owner), Target::Content, take)]
                }
                _ => vec![o],
            };
            out = unite(out, more);
        }
        out
    }

    /// A closure copies what it captures, and with that what those look into.
    pub(super) fn captured(&mut self, d: &LambdaDecl, st: &State) -> Vec<Origin> {
        let mut out = Vec::new();
        for name in captured_names(d) {
            if st.has_root(&name) {
                out = unite(out, self.read(&name, false, st));
            }
        }
        out
    }

    /// The owners the value of `e` looks into.
    pub(super) fn origins(&mut self, e: &Expr, st: &State) -> Vec<Origin> {
        match &e.kind {
            ExprKind::Cast(inner, _) => {
                let found = self.origins(inner, st);
                self.cast_origins(e, inner, found)
            }
            // Joining two strings copies them into a new one.
            ExprKind::Binary(BinOp::Add, ..) if self.ty.is_str(e) => Vec::new(),
            // Offsets and alignment masks keep pointing into the same owner.
            ExprKind::Binary(BinOp::Add | BinOp::AddWrap | BinOp::AddSat | BinOp::And | BinOp::Or, a, b) => {
                unite(self.origins(a, st), self.origins(b, st))
            }
            ExprKind::Binary(BinOp::Sub | BinOp::SubWrap | BinOp::SubSat, a, b) => {
                let (a, b) = (self.origins(a, st), self.origins(b, st));
                match (a.is_empty(), b.is_empty()) {
                    // The difference of two addresses is an offset, not an address.
                    (false, false) => Vec::new(),
                    (false, true) => a,
                    _ => b,
                }
            }
            ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => self.address(inner, e.span, st),
            ExprKind::Unary(UnOp::Deref, b) if self.ty.expr_holds_view(e) => {
                let paths = self.pointees(b, st);
                self.contents(&paths, e.span, st)
            }
            ExprKind::Ident(q) => self.value_at(e, q, false, st),
            ExprKind::Field(b, f, _) => self.field(e, b, f, st),
            ExprKind::Index(b, _) => self.element(e, b, st),
            ExprKind::IfElse(_, a, b) => unite(self.origins(a, st), self.origins(b, st)),
            ExprKind::StructLit(_, fields, _) => {
                let kept = self.handle_origins(e, e.span, st);
                fields.iter().fold(kept, |acc, (f, v, _)| {
                    if self.ty.is_handover(e, f, v) {
                        return acc;
                    }
                    unite(acc, self.origins(v, st))
                })
            }
            ExprKind::ArrayLit(items) => {
                items.iter().fold(Vec::new(), |acc, v| unite(acc, self.origins(v, st)))
            }
            ExprKind::ArrayRepeat(v, _) => self.origins(v, st),
            ExprKind::Lambda(d) => self.captured(d, st),
            ExprKind::Call(name, args, _) => self.call_result(e, name, args, st),
            _ => Vec::new(),
        }
    }
}

/// Names a closure body reads that are not its own parameters.
pub(super) fn captured_names(d: &LambdaDecl) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |n: &String| {
        if !d.params.iter().any(|p| &p.name == n) && !out.contains(n) {
            out.push(n.clone());
        }
    };
    walk_exprs(&d.body, &mut |x| match &x.kind {
        ExprKind::Ident(n) => add(n),
        ExprKind::Call(n, ..) => add(n),
        ExprKind::Lambda(inner) => captured_names(inner).iter().for_each(&mut add),
        _ => {}
    });
    out
}
