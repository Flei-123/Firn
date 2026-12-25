// SPDX-License-Identifier: MPL-2.0
//! The places the type check calls a raw pointer operation (SPEC 3.6).
//!
//! The check runs on the tree AFTER desugaring, so it must tell apart what
//! the program wrote from what the compiler made out of a reference, a
//! receiver or a text segment. That is decided here and nowhere else.

use crate::ast::{Expr, ExprKind, Param, TypeExpr, UnOp};
use crate::diag::{Diag, Span};
use crate::sema::Checker;
use crate::types::Type;

impl Checker<'_> {
    pub(crate) fn require_unsafe(&mut self, span: Span, what: &str) {
        if self.dg.is_probe() || self.unsafe_depth > 0 || !crate::unsafety::in_scope(span.file, self.dg.file_name(span.file)) {
            return;
        }
        match crate::unsafety::mode() {
            crate::unsafety::Mode::Off => {}
            crate::unsafety::Mode::Warn => {
                // A cache hit would hide the warning, so this build is not stored.
                crate::buildcache::taint();
                let msg = crate::unsafety::site_message(what);
                if crate::diag_json::on() {
                    let warning = Diag { msg, span, label: "here".into(), note: None, help: None };
                    eprint!("{}", self.dg.json_line("warning", &warning));
                } else {
                    let file = self.dg.file_name(span.file);
                    eprintln!("{}:{}:{}: {}", file, span.line, span.col, crate::codes::headline("warning", &msg));
                }
            }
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

    pub(crate) fn require_unsafe_index(&mut self, base: &Type, span: Span) {
        // Indexing a `&T` reaches into its container; there is no pointer arithmetic.
        let reference = matches!(base, Type::Ptr { reference: true, .. });
        if base.is_ptr() && !reference && !crate::gc::is_gc_ptr(base) {
            self.require_unsafe(span, "indexing a raw pointer");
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
        }
    }

    /// Is the address `e` stands for known to be good: `&x`, or a lent
    /// parameter as it was passed in?
    pub(crate) fn lends(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::Unary(UnOp::AddrOf, _)) || self.is_borrowed(e)
    }

    /// Is `e` the bare name of a lent parameter (`Param::borrows`)? A copy of it
    /// (`let q = self`) is an ordinary raw pointer again.
    fn is_borrowed(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Ident(n) if self.lookup_var(n).is_some_and(|v| v.borrowed))
    }
}
