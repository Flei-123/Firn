// SPDX-License-Identifier: MPL-2.0

use super::Alloc;
use crate::fir::{FTy, Inst, Op};

pub(super) fn emits_no_code(a: &Alloc, i: &Inst) -> bool {
    match (&i.op, i.dst) {
        (Op::Const(_), Some(d)) => a.imm(d).is_some(),
        (Op::Copy { src }, Some(d)) => {
            !i.ty.is_float() && i.ty != FTy::V128 && a.alias.get(src).is_none() && a.loc(d) == a.loc(*src)
        }
        _ => false,
    }
}
