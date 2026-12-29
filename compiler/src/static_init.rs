// SPDX-License-Identifier: MPL-2.0
//! r679: the initial values of a `static` that need more than plain octets --
//! a `str` (its octets plus their address) and an empty container.
//!
//! Twin: `static_special` in lib/firnc1/sema.fi.

use crate::ast::{Expr, ExprKind, Param, Stmt};
use crate::diag::Span;
use crate::sema::Checker;
use crate::types::Type;

/// The finished octets of one `static` and the places inside them that take the
/// address of another data label.
#[derive(Default)]
pub(crate) struct Image {
    pub(crate) bytes: Vec<u8>,
    pub(crate) relocs: Vec<(u64, String)>,
}

impl Image {
    /// Appends `other` behind the current octets.
    pub(crate) fn append(&mut self, other: &Image) {
        let at = self.bytes.len() as u64;
        self.relocs.extend(other.relocs.iter().map(|(o, l)| (at + o, l.clone())));
        self.bytes.extend_from_slice(&other.bytes);
    }

    /// Writes `other` over the octets from `at` on.
    pub(crate) fn place(&mut self, at: usize, other: &Image) {
        self.relocs.extend(other.relocs.iter().map(|(o, l)| (at as u64 + o, l.clone())));
        self.bytes[at..at + other.bytes.len()].copy_from_slice(&other.bytes);
    }
}

type Outcome = Result<(), (Span, String)>;

/// Bounds the walk through forwarding constructors (and ends call cycles).
const FORWARD_LIMIT: usize = 8;

/// Puts the arguments of a constant constructor in place of its parameters.
fn substitute(e: &mut Expr, params: &[Param], args: &[Expr]) {
    match &mut e.kind {
        ExprKind::Ident(n) => {
            if let Some(a) = params.iter().position(|p| p.name == *n).and_then(|i| args.get(i)) {
                *e = a.clone();
            }
        }
        ExprKind::StructLit(_, fields, _) => fields.iter_mut().for_each(|(_, v, _)| substitute(v, params, args)),
        ExprKind::Cast(inner, _) | ExprKind::Unary(_, inner) => substitute(inner, params, args),
        _ => {}
    }
}

impl Checker<'_> {
    /// `None`: nothing special, the value is evaluated as written.
    pub(crate) fn static_special(&mut self, e: &Expr, ty: &Type, out: &mut Image) -> Option<Outcome> {
        if matches!(e.kind, ExprKind::StructLit(..)) {
            return None;
        }
        if crate::strtype::is_str(ty) {
            return Some(self.static_str(e, ty, out));
        }
        let Type::Struct(i) = ty else { return None };
        // Plain data comes out of the 'const fn' evaluator. Forwarding below is
        // only for what it cannot hold: texts and empty containers.
        if let Some(done) = self.static_computed(e, ty, out) {
            return Some(done);
        }
        let literal = self.constant_constructor(e);
        match literal {
            Some(lit) => Some(self.static_bytes(&lit, ty, out)),
            None if self.tcx.structs.get(*i).is_some_and(|d| d.name.starts_with("Vec__")) => Some(Err((
                e.span,
                "a 'Vec' static can only start empty ('Vec[T].new()'); push the elements in 'main'".to_string(),
            ))),
            None => None,
        }
    }

    fn static_computed(&mut self, e: &Expr, ty: &Type, out: &mut Image) -> Option<Outcome> {
        if !matches!(e.kind, ExprKind::Call(..)) || self.holds_str(ty) {
            return None;
        }
        let value = self.run_constant(e).ok()?;
        let mut bytes = Vec::new();
        crate::comptime_value::encode(&value, ty, &self.tcx, e.span, &mut bytes).ok()?;
        out.bytes.extend_from_slice(&bytes);
        Some(Ok(()))
    }

    /// The octets live in `.rodata` like those of a literal; the static holds
    /// their address and count.
    fn static_str(&mut self, e: &Expr, ty: &Type, out: &mut Image) -> Outcome {
        let octets = self.const_octets(e, 0)?;
        let Type::Struct(i) = ty else { return Err((e.span, "unknown struct type".to_string())) };
        let fields = &self.tcx.structs[*i].fields;
        let at = |name: &str| fields.iter().find(|f| f.name == name).map(|f| f.offset as usize);
        let (Some(ptr), Some(len)) = (at(crate::strtype::F_PTR), at(crate::strtype::F_LEN)) else {
            return Err((e.span, "'str' without its two fields".to_string()));
        };
        let start = out.bytes.len();
        out.bytes.resize(start + self.tcx.size_of(ty) as usize, 0);
        let n = start + len;
        out.bytes[n..n + 8].copy_from_slice(&(octets.len() as u64).to_le_bytes());
        if !octets.is_empty() {
            let label = crate::statics::label_of(&crate::statics::intern_text(&octets));
            out.relocs.push(((start + ptr) as u64, label));
        }
        Ok(())
    }

    /// `Vec[T].new()`, `Atomic[T].new(0)` and their like: a call of a function whose
    /// whole body returns a struct literal, or hands on to such a function
    /// (`Vec[T].new` -> `vec_new[T]`). The literal, with the arguments in place of the
    /// parameters, is the value.
    fn constant_constructor(&self, e: &Expr) -> Option<Expr> {
        let mut at = e.clone();
        for _ in 0..FORWARD_LIMIT {
            at = self.sole_result(&at)?;
            if matches!(at.kind, ExprKind::StructLit(..)) {
                return Some(at);
            }
        }
        None
    }

    /// What the call `e` returns when the callee consists of one `return`.
    fn sole_result(&self, e: &Expr) -> Option<Expr> {
        let ExprKind::Call(name, args, _) = &e.kind else { return None };
        let is_value = |n: &str| self.statics.contains_key(n) || self.consts.contains_key(n);
        let (full, rest) = match crate::typecall::target(&self.fns, name, args, is_value) {
            Some(full) => (full, &args[1..]),
            None => (name.clone(), &args[..]),
        };
        // SAFETY: the program outlives the check that set the pointer
        let prog = unsafe { &*self.prog? };
        let callee = prog.funcs.iter().find(|f| f.name == full)?;
        if callee.passed() {
            crate::recheck::want_body(&full);
            return None;
        }
        if callee.params.len() != rest.len() {
            return None;
        }
        match callee.body.stmts.as_slice() {
            [Stmt::Return { value: Some(v), .. }] => {
                let mut value = v.clone();
                substitute(&mut value, &callee.params, rest);
                Some(value)
            }
            _ => None,
        }
    }

    /// Does a value of type `t` hold a `str` by value? Its octets may live on
    /// the collected heap, which the collector does not look for in `.data`.
    pub(crate) fn holds_str(&self, t: &Type) -> bool {
        if crate::strtype::is_str(t) {
            return true;
        }
        match t {
            Type::Array(e, _) => self.holds_str(e),
            Type::Struct(i) => self.tcx.structs.get(*i).is_some_and(|d| d.fields.iter().any(|f| self.holds_str(&f.ty))),
            _ => false,
        }
    }
}
