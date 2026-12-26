// SPDX-License-Identifier: MPL-2.0
//! N13: a `Gc[T]` turned into a raw pointer hides the object from the collector
//! (an integer or raw memory is no root), so the program has to say `unsafe`.
//!
//! Twin: `gc_raw_cast` in `lib/firnc1/sema.fi`.

use crate::ast::TypeExpr;
use crate::diag::Span;
use crate::gc::is_gc_ptr;
use crate::sema::Checker;
use crate::types::Type;

pub(crate) fn check(ck: &mut Checker, (src, dst): (&Type, &Type), target: &TypeExpr, span: Span) {
    let leaves_collector = is_gc_ptr(src) && dst.is_ptr() && !is_gc_ptr(dst) && !crate::iface::is_dyn(&ck.tcx, dst);
    if leaves_collector && !crate::unsafety::is_generated_type(target) {
        ck.require_unsafe(span, "turning a Gc[T] into a raw pointer");
    }
}
