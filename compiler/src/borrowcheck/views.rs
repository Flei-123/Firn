use super::path::{arg_path, place_path, place_root};
use super::state::{Origin, State, Target};
use crate::ast::{BinOp, Expr, ExprKind, UnOp};
use crate::diag::Span;
use crate::fx::HashMap;
use crate::sema::FnSig;
use crate::types::{Type, TypeCtx};

const VIEW_FNS: &[&str] = &["rt__buf_str", "rt__buf_data", "rt__buf_ptr"];
const VIEW_GENERIC_FNS: &[&str] = &["vec_ptr__", "vec_elem_ptr__"];
const POINTER_FIELDS: &[&str] = &["ptr", "p"];
const LENGTH_FIELDS: &[&str] = &["len", "n", "cap"];

pub(super) struct Types<'a> {
    pub tcx: &'a TypeCtx,
    pub fns: &'a HashMap<String, FnSig>,
    pub tys: &'a [Type],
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

    fn owns_buffer(&self, e: &Expr) -> bool {
        self.struct_name(e).is_some_and(|n| n.starts_with("Vec__") || n == "rt__Buf")
    }

    fn is_str(&self, e: &Expr) -> bool {
        self.of(e).is_some_and(crate::strtype::is_str_like)
    }

    pub fn is_struct(&self, e: &Expr) -> bool {
        matches!(self.of(e), Some(Type::Struct(_)))
    }

    /// `s.n`, `v.len`: reading the length of a stale view touches no memory.
    pub fn is_length_read(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field(b, f, _) => LENGTH_FIELDS.contains(&f.as_str()) && self.is_struct(b),
            _ => false,
        }
    }

    fn is_vec_slice(&self, name: &str, args: &[Expr]) -> bool {
        match args.first().and_then(|a| self.of(a)) {
            Some(t) => crate::foreach::is_vec_slice(self.tcx, self.fns, name, t, args.len()),
            None => false,
        }
    }
}

fn buffer_of(owner: Option<String>, take: Span, st: &State) -> Option<Origin> {
    let owner = owner?;
    match st.find(&owner) {
        // `let p = &b`: the buffer belongs to `b`, not to `p`.
        Some(en) if en.origin.target == Target::Place => {
            Some(Origin { owner: en.origin.owner.clone(), target: Target::Buffer, take, dead: None })
        }
        Some(en) => Some(en.origin.clone()),
        None => Some(Origin { owner, target: Target::Buffer, take, dead: None }),
    }
}

/// What the address of `e` points into, when a heap buffer lies on the way.
fn inside_buffer(e: &Expr, take: Span, ty: &Types, st: &State) -> Option<Origin> {
    match &e.kind {
        ExprKind::Field(b, ..) => match ty.of(b) {
            Some(Type::Ptr { .. }) => origin(b, ty, st),
            _ => inside_buffer(b, take, ty, st),
        },
        ExprKind::Index(b, _) if ty.owns_buffer(b) => buffer_of(arg_path(b), take, st),
        ExprKind::Index(b, _) => match ty.of(b) {
            Some(Type::Array(..)) => inside_buffer(b, take, ty, st),
            _ => origin(b, ty, st),
        },
        ExprKind::Unary(UnOp::Deref, b) => origin(b, ty, st),
        _ => None,
    }
}

/// `&s` of a view `s` leads into the buffer as well (`&v[a..b]` is `let s = v[a..b]` and `&s`).
fn view_behind(e: &Expr, ty: &Types, st: &State) -> Option<Origin> {
    let ExprKind::Ident(q) = &e.kind else { return None };
    st.find(q).filter(|en| ty.is_struct(e) && en.origin.target == Target::Buffer).map(|en| en.origin.clone())
}

fn address_of(e: &Expr, inner: &Expr, ty: &Types, st: &State) -> Option<Origin> {
    if let Some(o) = inside_buffer(inner, e.span, ty, st).or_else(|| view_behind(inner, ty, st)) {
        return Some(o);
    }
    match place_root(inner) {
        Some((_, false)) => Some(Origin {
            owner: place_path(inner).or_else(|| place_root(inner).map(|r| r.0.to_string()))?,
            target: Target::Place,
            take: e.span,
            dead: None,
        }),
        _ => None,
    }
}

fn from_call(e: &Expr, name: &str, args: &[Expr], ty: &Types, st: &State) -> Option<Origin> {
    let first = args.first()?;
    if VIEW_FNS.contains(&name) || VIEW_GENERIC_FNS.iter().any(|p| name.starts_with(p)) {
        return buffer_of(arg_path(first), e.span, st);
    }
    if ty.is_vec_slice(name, args) {
        return buffer_of(arg_path(first), e.span, st);
    }
    if crate::impls::method_name(name) == Some("slice") && ty.is_str(first) {
        return origin(first, ty, st);
    }
    None
}

/// The place or buffer the value of `e` points into, if that is known.
pub(super) fn origin(e: &Expr, ty: &Types, st: &State) -> Option<Origin> {
    match &e.kind {
        ExprKind::Cast(inner, _) => origin(inner, ty, st),
        // Joining two strings copies them into a new one.
        ExprKind::Binary(BinOp::Add, ..) if ty.is_str(e) => None,
        ExprKind::Binary(BinOp::Add, a, b) => origin(a, ty, st).or_else(|| origin(b, ty, st)),
        ExprKind::Binary(BinOp::Sub, a, b) => match (origin(a, ty, st), origin(b, ty, st)) {
            // The difference of two addresses is an offset, not an address.
            (Some(_), Some(_)) => None,
            (a, b) => a.or(b),
        },
        ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => address_of(e, inner, ty, st),
        ExprKind::Ident(q) => st.find(q).map(|en| en.origin.clone()),
        ExprKind::IfElse(_, a, b) => origin(a, ty, st).or_else(|| origin(b, ty, st)),
        ExprKind::Field(b, f, _) if POINTER_FIELDS.contains(&f.as_str()) => {
            if ty.owns_buffer(b) {
                buffer_of(arg_path(b), e.span, st)
            } else if ty.is_str(b) {
                origin(b, ty, st)
            } else {
                None
            }
        }
        ExprKind::StructLit(_, fields, _) if ty.is_str(e) => {
            fields.iter().find_map(|(_, v, _)| origin(v, ty, st))
        }
        ExprKind::Call(name, args, _) => from_call(e, name, args, ty, st),
        _ => None,
    }
}
