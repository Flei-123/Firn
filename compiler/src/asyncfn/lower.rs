// SPDX-License-Identifier: MPL-2.0
//! `fut.await` as FIR: ask the runtime whether to suspend, leave the function
//! through its own cleanup if it was cancelled, then take the value.

use std::cell::RefCell;

use crate::ast::Expr;
use crate::diag::Span;
use crate::fir::{FTy, Op, Term, Val};
use crate::lower::Lower;
use crate::types::Type;

pub(super) const PARK: &str = "coro__park";
pub(super) const SUSPEND: &str = "coro__suspend";
pub(super) const CANCELLED: &str = "coro__cancelled";
const RELEASE: &str = "coro__release";

/// Called by the code `split` writes, not by the lowered program itself.
pub(crate) const PASS_RUNTIME: [&str; 3] = ["coro__enter", "coro__leave", "coro__current"];

/// An async body that has been lowered and still has to be split.
#[derive(Clone)]
pub(super) struct Body {
    pub name: String,
    pub value_size: u64,
    /// The value is returned through a hidden first parameter.
    pub sret: bool,
}

thread_local! {
    static BODIES: RefCell<Vec<Body>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn reset() {
    BODIES.with(|b| b.borrow_mut().clear());
}

pub(crate) fn note_body(name: &str, value_size: u64, sret: bool) {
    BODIES.with(|b| b.borrow_mut().push(Body { name: name.to_string(), value_size, sret }));
}

pub(crate) fn is_body(name: &str) -> bool {
    BODIES.with(|b| b.borrow().iter().any(|x| x.name == name))
}

pub(super) fn take_bodies() -> Vec<Body> {
    BODIES.with(|b| std::mem::take(&mut *b.borrow_mut()))
}

fn call(lo: &mut Lower, ty: FTy, name: &str, args: Vec<Val>) -> Val {
    lo.push(ty, Op::Call { name: name.to_string(), args })
}

fn call_void(lo: &mut Lower, name: &str, args: Vec<Val>) {
    lo.push_void(FTy::Void, Op::Call { name: name.to_string(), args });
}

/// Address of a slot holding the awaited value.
pub(crate) fn await_addr(lo: &mut Lower, base: &Expr, whole: &Expr, span: Span) -> Option<Val> {
    let fut = lo.lower_expr(base)?;
    let pending = call(lo, FTy::Bool, PARK, vec![fut]);
    let (susp, cont) = (lo.new_block(), lo.new_block());
    lo.set_term(Term::BrCond { cond: pending, then_bb: susp, else_bb: cont });
    lo.cur = susp;
    call_void(lo, SUSPEND, Vec::new());
    lo.set_term(Term::Br(cont));
    lo.cur = cont;
    let gone = call(lo, FTy::Bool, CANCELLED, Vec::new());
    let (bail, ok) = (lo.new_block(), lo.new_block());
    lo.set_term(Term::BrCond { cond: gone, then_bb: bail, else_bb: ok });
    lo.cur = bail;
    lo.ret_term(None);
    lo.cur = ok;
    let cell = match lo.ty_of(base) {
        Type::Ptr { inner, .. } => *inner,
        _ => return lo.ice(span, "awaiting something that is no future"),
    };
    let Type::Struct(cell) = cell else { return lo.ice(span, "awaiting something that is no future") };
    let src = lo.field_addr(fut, cell, "val", span)?;
    let (size, align) = lo.size_align(&lo.ty_of(whole));
    let slot = lo.alloca(size, align);
    lo.push_void(FTy::Void, Op::CopyMem { dst: slot, src, size });
    call_void(lo, RELEASE, vec![fut]);
    Some(slot)
}
