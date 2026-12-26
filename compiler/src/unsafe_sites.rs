// SPDX-License-Identifier: MPL-2.0
//! The places the type check calls a raw pointer operation (SPEC 3.6).
//!
//! The check runs on the tree AFTER desugaring, so it must tell apart what
//! the program wrote from what the compiler made out of a reference, a
//! receiver or a text segment. That is decided here and nowhere else.

use crate::ast::{Expr, ExprKind, Param, TypeExpr, UnOp};
use crate::diag::Span;
use crate::sema::Checker;
use crate::types::Type;

impl Checker<'_> {
    pub(crate) fn require_unsafe(&mut self, span: Span, what: &str) {
        if self.dg.is_probe() || self.unsafe_depth > 0 || !crate::unsafety::in_scope(span.file, self.dg.file_name(span.file)) {
            return;
        }
        match crate::unsafety::mode() {
            crate::unsafety::Mode::Off => {}
            crate::unsafety::Mode::Warn => self.dg.warn(span, crate::unsafety::site_message(what)),
            crate::unsafety::Mode::Error => {
                self.dg.error(span, crate::unsafety::site_message(what));
            }
        }
    }

    /// A read or write of what `ptr` points at.
    pub(crate) fn require_unsafe_deref(&mut self, ptr: &Expr, span: Span) {
        if !self.is_borrowed(ptr) && !crate::opexpand::is_generated_place(ptr) {
            self.require_unsafe(span, "dereferencing a raw pointer");
        }
    }

    pub(crate) fn require_unsafe_index(&mut self, expr: &Expr, base: &Type, span: Span) {
        // Indexing a `&T`, or a lent receiver of a container (`for x in self`),
        // reaches into the container; there is no pointer arithmetic.
        let reference = matches!(base, Type::Ptr { reference: true, .. });
        let lent_container = matches!(base, Type::Ptr { inner, .. } if matches!(**inner, Type::Struct(_)))
            && self.is_borrowed(expr);
        if base.is_ptr() && !reference && !lent_container && !crate::gc::is_gc_ptr(base) {
            self.require_unsafe(span, "indexing a raw pointer");
        }
    }

    /// `arg` goes to a parameter that reaches through it without `unsafe`, so a
    /// raw pointer has to be vouched for here.
    pub(crate) fn require_unsafe_lend(&mut self, arg: &Expr) {
        let ty = self.expr_types.get(arg.id as usize).cloned().unwrap_or(Type::Error);
        let raw = matches!(ty, Type::Ptr { reference: false, .. }) && !crate::gc::is_gc_ptr(&ty);
        if raw && !self.lends(arg) && !crate::opexpand::is_generated_place(arg) {
            self.require_unsafe(arg.span, crate::unsafety::LEND_SITE);
        }
    }

    /// The parameters of `callee` whose pointer type hides that they are lent.
    pub(crate) fn require_unsafe_lent_params(&mut self, callee: &str, args: &[Expr]) {
        for (i, a) in args.iter().enumerate() {
            if crate::unsafety::is_lent_param(callee, i) {
                self.require_unsafe_lend(a);
            }
        }
    }

    /// `operand as T` where one side is a raw pointer. A cast whose target type
    /// has no position was written by the compiler (`unsafety::generated_type`).
    pub(crate) fn require_unsafe_cast(&mut self, operand: &Expr, types: (&Type, &Type), target: &TypeExpr, span: Span) {
        let (src, dst) = types;
        let raw = (src.is_ptr() || dst.is_ptr()) && !crate::gc::is_gc_ptr(src);
        if raw && !crate::unsafety::is_generated_type(target) && !self.makes_interface_value(operand, dst) {
            self.require_unsafe(span, "a raw pointer cast");
        }
    }

    /// `(&x) as dyn I` is how an interface value is made; the address is known
    /// to be good, unlike that of a pointer kept in a variable.
    fn makes_interface_value(&self, operand: &Expr, dst: &Type) -> bool {
        self.lends(operand) && crate::iface::is_dyn(&self.tcx, dst)
    }

    pub(crate) fn declare_param(&mut self, p: &Param, ty: Type) {
        self.declare_var(&p.name, ty, false, p.span);
        if let Some(v) = self.scopes.last_mut().and_then(|s| s.get_mut(&p.name)) {
            v.borrowed = p.borrows();
            v.read_only = p.refk == 1;
        }
    }

    /// Is the address `e` stands for known to be good: `&x`, `inout x`, or a lent
    /// parameter as it was passed in?
    pub(crate) fn lends(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, _)) || self.is_borrowed(e)
    }

    /// Is `e` the bare name of a lent parameter (`Param::borrows`)? A copy of it
    /// (`let q = self`) is an ordinary raw pointer again.
    fn is_borrowed(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Ident(n) if self.lookup_var(n).is_some_and(|v| v.borrowed))
    }
}
