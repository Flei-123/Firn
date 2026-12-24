// SPDX-License-Identifier: MPL-2.0
//! `==` of the values the compiler can compare by itself: numbers, `bool`,
//! pointers, `str` and tuples of those (r364). Used by the tuple operator and
//! by `x in array` (`membership.rs`).
//!
//! Twin: the `value_eq` functions of lib/firnc1/sema.fi and lower.fi.

use crate::abi::Word;
use crate::diag::Span;
use crate::fir::{BinOp as FBin, CmpOp, FTy, Op, Val};
use crate::lower::Lower;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

/// The fields of a tuple type (their struct is named like the type, `(A, B)`).
pub(crate) fn tuple_fields(tcx: &TypeCtx, t: &Type) -> Option<(usize, Vec<(String, Type)>)> {
    let Type::Struct(i) = t else { return None };
    let decl = tcx.structs.get(*i)?;
    decl.name.starts_with('(').then(|| (*i, decl.fields.iter().map(|f| (f.name.clone(), f.ty.clone())).collect()))
}

/// Checks that `t` can be compared and pulls in what the comparison needs.
/// `false`: it cannot, the caller reports it.
pub(crate) fn comparable(ck: &mut Checker, t: &Type, op: &str, at: Span) -> bool {
    if crate::strtype::is_str_like(t) {
        crate::strtype::need(ck, crate::strtype::FN_EQ, op, at);
        return true;
    }
    match tuple_fields(&ck.tcx, t) {
        Some((_, fields)) => fields.iter().all(|(_, field)| comparable(ck, field, op, at)),
        None => crate::lower::scalar_fty_pub(t).is_some() || t.is_error(),
    }
}

/// Are the two values of type `t` at `a` and `b` equal?
pub(crate) fn lower(lo: &mut Lower, a: Val, b: Val, t: &Type, at: Span) -> Option<Val> {
    if let Some(ft) = crate::lower::scalar_fty_pub(t) {
        let (x, y) = (lo.load(ft, a), lo.load(ft, b));
        return Some(lo.push(FTy::Bool, Op::Cmp { op: CmpOp::Eq, ty: ft, a: x, b: y }));
    }
    if crate::strtype::is_str_like(t) {
        let (size, _) = lo.size_align(t);
        let mut args = lo.load_words(a, size, &[Word::Int, Word::Int])?;
        args.extend(lo.load_words(b, size, &[Word::Int, Word::Int])?);
        return Some(lo.push(FTy::Bool, Op::Call { name: crate::strtype::FN_EQ.to_string(), args }));
    }
    let (sidx, fields) = tuple_fields(&lo.info.tcx, t)?;
    let mut all: Option<Val> = None;
    for (name, field) in fields {
        let fa = lo.field_addr(a, sidx, &name, at)?;
        let fb = lo.field_addr(b, sidx, &name, at)?;
        let same = lower(lo, fa, fb, &field, at)?;
        all = Some(match all {
            Some(before) => lo.push(FTy::Bool, Op::Bin(FBin::And, before, same)),
            None => same,
        });
    }
    all
}
