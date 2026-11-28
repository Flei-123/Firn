// SPDX-License-Identifier: MPL-2.0
use crate::ast::Expr;
use crate::fir::{Term, Val};
use crate::lower::Lower;

pub(crate) fn write_into(lo: &mut Lower, addr: Val, cond: &Expr, a: &Expr, b: &Expr) -> Option<()> {
    let cv = lo.lower_expr(cond)?;
    let then_bb = lo.new_block();
    let else_bb = lo.new_block();
    let join_bb = lo.new_block();
    lo.set_term(Term::BrCond { cond: cv, then_bb, else_bb });
    for (bb, branch) in [(then_bb, a), (else_bb, b)] {
        lo.cur = bb;
        lo.write_into(addr, branch)?;
        if !lo.terminated() {
            lo.set_term(Term::Br(join_bb));
        }
    }
    lo.cur = join_bb;
    Some(())
}

pub(crate) fn lower_addr(lo: &mut Lower, e: &Expr, cond: &Expr, a: &Expr, b: &Expr) -> Option<Val> {
    let t = lo.ty_of(e);
    let (size, align) = lo.size_align(&t);
    let slot = lo.alloca(size, align);
    write_into(lo, slot, cond, a, b)?;
    Some(slot)
}
