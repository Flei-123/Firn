//! What the types of a program say about views: which values can look into
//! memory somebody else owns, and which own a buffer.

use crate::ast::{Expr, ExprKind};
use crate::fx::HashSet;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

const LENGTH_FIELDS: &[&str] = &["len", "n", "cap"];
/// A recursive type ends here; deeper fields are assumed to hold a view.
const MAX_DEPTH: u32 = 8;
/// How deep the fields of an argument are searched for buffers.
const MAX_BUFFER_PATH: usize = 3;

fn is_buffer_struct(name: &str) -> bool {
    name.starts_with("Vec__") || name == "rt__Buf"
}

pub(super) struct Types<'a> {
    pub ck: &'a Checker<'a>,
    pub tcx: &'a TypeCtx,
    pub fns: &'a crate::fntable::FnTable,
    pub tys: &'a [Type],
    pub drops: HashSet<usize>,
}

impl<'a> Types<'a> {
    pub fn of(&self, e: &Expr) -> Option<&'a Type> {
        self.tys.get(e.id as usize)
    }

    fn struct_name(&self, e: &Expr) -> Option<&'a str> {
        let t = match self.of(e)? {
            Type::Ptr { inner, .. } => &**inner,
            t => t,
        };
        match t {
            Type::Struct(i) => self.tcx.structs.get(*i).map(|s| s.name.as_str()),
            _ => None,
        }
    }

    pub fn owns_buffer(&self, e: &Expr) -> bool {
        self.struct_name(e).is_some_and(is_buffer_struct)
    }

    /// The `ptr` word of one `Vec`/`rt.Buf` copied verbatim into that of
    /// another hands the buffer over; anything computed from it is a view.
    pub fn is_handover(&self, owner: &Expr, field: &str, value: &Expr) -> bool {
        let source = match &value.kind {
            ExprKind::Cast(inner, _) => &**inner,
            _ => value,
        };
        field == "ptr"
            && self.owns_buffer(owner)
            && matches!(&source.kind, ExprKind::Field(b, f, _) if f == "ptr" && self.owns_buffer(b))
    }

    /// A `Gc[C]` value: its fields are tracked like those of a struct value.
    pub fn is_gc_handle(&self, e: &Expr) -> bool {
        self.of(e).is_some_and(crate::gc::is_gc_ptr)
    }

    pub fn is_str(&self, e: &Expr) -> bool {
        self.of(e).is_some_and(crate::strtype::is_str_like)
    }

    pub fn is_struct(&self, e: &Expr) -> bool {
        matches!(self.of(e), Some(Type::Struct(_)))
    }

    pub fn is_reference(&self, e: &Expr) -> bool {
        matches!(self.of(e), Some(Type::Ptr { reference: true, .. }))
    }

    /// Can a value of this type hold a pointer: a view, a reference, a closure?
    pub fn holds_view(&self, t: &Type) -> bool {
        self.holds_view_at(t, 0, &mut Vec::new())
    }

    /// `objects`: the classes looked at already. The question is whether any view
    /// is reachable, so each class is walked once, however often it is named.
    fn holds_view_at(&self, t: &Type, depth: u32, objects: &mut Vec<usize>) -> bool {
        match t {
            // The collector keeps the object alive, not the buffers its fields look
            // into (docs/SAFETY.md, N8).
            _ if crate::gc::is_gc_ptr(t) => {
                let Type::Ptr { inner, .. } = t else { return false };
                let Type::Struct(i) = &**inner else { return self.holds_view_at(inner, depth, objects) };
                if objects.contains(i) {
                    return false;
                }
                objects.push(*i);
                self.holds_view_at(inner, depth, objects)
            }
            Type::Ptr { .. } | Type::Fn { .. } => true,
            Type::Array(e, _) => self.holds_view_at(e, depth, objects),
            Type::Struct(i) => {
                let Some(s) = self.tcx.structs.get(*i) else { return true };
                // `Vec`, `rt.Buf` and `str` keep their address in an integer or
                // raw word; a slice of them is a view.
                depth >= MAX_DEPTH
                    || is_buffer_struct(&s.name)
                    || crate::strtype::is_str_like(t)
                    || s.fields.iter().any(|f| self.holds_view_at(&f.ty, depth + 1, objects))
                    || self.type_args(s).iter().any(|a| self.holds_safe_view_at(a, depth + 1))
            }
            _ => false,
        }
    }

    /// Is `e` a `Gc` handle whose object can hold views?
    pub fn is_tracked_handle(&self, e: &Expr) -> bool {
        self.of(e).is_some_and(|t| crate::gc::is_gc_ptr(t) && self.holds_view(t))
    }

    /// Where the buffers of a value of type `t` sit, as paths below it: `.v`, `.a.b`.
    pub fn buffer_paths(&self, t: &Type) -> Vec<String> {
        let mut out = Vec::new();
        self.buffer_paths_at(t, "", &mut out);
        out
    }

    fn buffer_paths_at(&self, t: &Type, at: &str, out: &mut Vec<String>) {
        let Type::Struct(i) = t else { return };
        let Some(s) = self.tcx.structs.get(*i) else { return };
        if is_buffer_struct(&s.name) || crate::strtype::is_str_like(t) {
            out.push(at.to_string());
        } else if at.matches('.').count() < MAX_BUFFER_PATH {
            for f in &s.fields {
                self.buffer_paths_at(&f.ty, &format!("{at}.{}", f.name), out);
            }
        }
    }

    /// Can a value of this type hold a view that safe code may read: `str`,
    /// `&T`, a closure, a `dyn` value, or a container of those?
    pub fn holds_safe_view(&self, t: &Type) -> bool {
        self.holds_safe_view_at(t, 0)
    }

    fn holds_safe_view_at(&self, t: &Type, depth: u32) -> bool {
        if self.tcx.gc_class_name(t).is_some() {
            return false;
        }
        match t {
            Type::Ptr { reference, .. } => *reference,
            Type::Fn { .. } => true,
            Type::Array(e, _) => self.holds_safe_view_at(e, depth),
            Type::Struct(i) => {
                let Some(s) = self.tcx.structs.get(*i) else { return true };
                if depth >= MAX_DEPTH || crate::strtype::is_str_like(t) || crate::iface::is_dyn(self.tcx, t) {
                    return true;
                }
                if is_buffer_struct(&s.name) {
                    return self.ck.seq_elem_quiet(t).is_some_and(|el| self.holds_safe_view_at(&el, depth + 1));
                }
                s.fields.iter().any(|f| self.holds_safe_view_at(&f.ty, depth + 1))
                    || self.type_args(s).iter().any(|a| self.holds_safe_view_at(a, depth + 1))
            }
            _ => false,
        }
    }

    /// A view, or an integer wide enough to carry an address.
    pub fn holds_address(&self, t: &Type) -> bool {
        matches!(t, Type::I64 | Type::U64 | Type::Usize | Type::Isize) || self.holds_view(t)
    }

    pub fn expr_holds_safe_view(&self, e: &Expr) -> bool {
        self.of(e).is_none_or(|t| self.holds_safe_view(t))
    }

    pub fn expr_holds_view(&self, e: &Expr) -> bool {
        self.of(e).is_none_or(|t| self.holds_view(t))
    }

    pub fn expr_holds_address(&self, e: &Expr) -> bool {
        self.of(e).is_none_or(|t| self.holds_address(t))
    }

    /// Is `e` a `Vec` whose elements are views themselves?
    pub fn elements_hold_views(&self, e: &Expr) -> bool {
        let Some(t @ Type::Struct(_)) = self.of(e) else { return false };
        self.ck.seq_elem_quiet(t).is_some_and(|el| self.holds_view(&el))
    }

    pub fn is_dropped(&self, t: &Type) -> bool {
        crate::moves::nontrivial_in(self.tcx, &self.drops, t, 0)
    }

    /// `s.n`, `v.len`: reading the length of a stale view touches no memory.
    pub fn is_length_read(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field(b, f, _) => LENGTH_FIELDS.contains(&f.as_str()) && self.is_struct(b),
            _ => false,
        }
    }

    /// `v.copy()` and `v[a:b:c]`: sugar that builds a new `Vec`.
    pub fn is_vec_copy(&self, name: &str, args: &[Expr]) -> bool {
        use crate::foreach::{vec_sugar, VecSugar};
        args.first().and_then(|a| self.of(a)).is_some_and(|t| {
            matches!(vec_sugar(self.tcx, self.fns, name, t, args.len()), Some(VecSugar::Copy | VecSugar::Step))
        })
    }

    pub fn is_vec_slice(&self, name: &str, args: &[Expr]) -> bool {
        match args.first().and_then(|a| self.of(a)) {
            Some(t) => crate::foreach::is_vec_slice(self.tcx, self.fns, name, t, args.len()),
            None => false,
        }
    }
}
