// SPDX-License-Identifier: MPL-2.0
//! Sequence patterns (`[]`, `[a, ..]`, `[.., last]`, `[a, ..rest]`) over fixed
//! arrays, `Vec` and its views: type check, coverage by length, lowering.
//!
//! Twin: lib/firnc1/patseq.fi.

use crate::diag::Span;
use crate::fir::{BlockId, CmpOp, FTy, Op, Val};
use crate::lower::Lower;
use crate::match_pattern::Pattern;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

/// What the type check knows about the value a sequence pattern takes apart.
#[derive(Clone, Debug)]
pub(crate) struct SeqShape {
    pub(crate) elem: Type,
    /// The length of a fixed array; `None` for a `Vec`.
    pub(crate) len: Option<u64>,
}

/// The `..` of a sequence pattern and the name behind it.
#[derive(Clone, Debug)]
pub(crate) struct Rest {
    /// The number of items in front of the `..`.
    pub(crate) at: usize,
    pub(crate) name: Option<(String, Span)>,
}

/// Is every value of the shape matched? (items are checked by the caller)
pub(crate) fn length_always_fits(items: usize, rest: &Option<Rest>, shape: &Option<SeqShape>) -> bool {
    match shape.as_ref().and_then(|s| s.len) {
        Some(len) => rest.is_some() || items as u64 == len,
        None => rest.is_some() && items == 0,
    }
}

fn element_type(ck: &mut Checker, ty: &Type) -> Option<(Type, Option<u64>)> {
    if let Type::Array(elem, len) = ty {
        return Some(((**elem).clone(), Some(*len)));
    }
    if crate::strtype::is_str_like(ty) {
        return None;
    }
    crate::foreach::seq_elem(ck, ty).map(|elem| (elem, None))
}

pub(crate) fn check(ck: &mut Checker, pat: &mut Pattern, ty: &Type) {
    let Pattern::Seq { items, rest, shape, span } = pat else { return };
    let found = element_type(ck, ty);
    if found.is_none() && !ty.is_error() {
        let name = ck.tcx.name_of(ty);
        ck.dg.error(*span, format!("sequence pattern does not fit the type {}", name));
    }
    let (elem, len) = found.unwrap_or((Type::Error, None));
    for item in items.iter_mut() {
        crate::match_check::check(ck, item, &elem);
    }
    let count = items.len() as u64;
    if let Some(n) = len.filter(|&n| count > n || (rest.is_none() && count != n)) {
        ck.dg.error(*span, format!("the pattern has {} elements, the array has {}", count, n));
    }
    let rest_ty = match len {
        Some(n) => Type::Array(Box::new(elem.clone()), n.saturating_sub(count)),
        None => ty.clone(),
    };
    if let Some(Rest { name: Some((name, at)), .. }) = rest {
        ck.declare_var(name, rest_ty, false, *at);
    }
    *shape = Some(SeqShape { elem, len });
}

// ------------------------------------------------------------- coverage

/// The columns a row contributes for sequences of `len` elements; `None` when
/// the row does not accept that length.
fn columns(pat: &Pattern, len: u64) -> Option<Vec<Pattern>> {
    let wild = |n: u64| (0..n).map(|_| Pattern::Wild(Span::none()));
    let Pattern::Seq { items, rest, .. } = pat else {
        return pat.is_irrefutable().then(|| wild(len).collect());
    };
    let count = items.len() as u64;
    match rest {
        None => (count == len).then(|| items.clone()),
        Some(r) if count <= len => {
            let mut out = items[..r.at].to_vec();
            out.extend(wild(len - count));
            out.extend_from_slice(&items[r.at..]);
            Some(out)
        }
        Some(_) => None,
    }
}

/// The lengths that behave differently under the patterns of the column.
fn lengths(heads: &[&Pattern], shape: &SeqShape) -> Vec<u64> {
    let (mut open, mut exact) = (0, None);
    for head in heads {
        if let Pattern::Seq { items, rest, .. } = head {
            let count = items.len() as u64;
            match rest {
                Some(_) => open = open.max(count),
                None => exact = exact.max(Some(count)),
            }
        }
    }
    match shape.len {
        // an array has one length; without an exact row only the ends matter
        Some(n) if exact.is_some() => vec![n],
        Some(n) => vec![n.min(open)],
        None => (0..=open.max(exact.map_or(0, |e| e + 1))).collect(),
    }
}

/// Coverage of a column of sequence patterns; `None` if it holds none.
pub(crate) fn covers(tcx: &TypeCtx, rows: &[Vec<Pattern>], rest_tys: &[Type]) -> Option<bool> {
    let heads: Vec<&Pattern> = rows.iter().map(|r| &r[0]).collect();
    let shape = heads.iter().find_map(|p| match p {
        Pattern::Seq { shape, .. } => shape.clone(),
        _ => None,
    })?;
    Some(lengths(&heads, &shape).into_iter().all(|len| {
        let spec = rows.iter().filter_map(|row| {
            let mut out = columns(&row[0], len)?;
            out.extend_from_slice(&row[1..]);
            Some(out)
        });
        let mut tys = vec![shape.elem.clone(); len as usize];
        tys.extend_from_slice(rest_tys);
        crate::match_cover::covers_all(tcx, spec.collect(), &tys)
    }))
}

// ------------------------------------------------------------- lowering

/// Where the elements lie and how many there are.
struct Elements {
    data: Val,
    len: Val,
    size: u64,
}

const VEC_LEN_OFFSET: u64 = 8;

fn elements(lo: &mut Lower, addr: Val, shape: &SeqShape) -> Elements {
    let size = lo.info.tcx.size_of(&shape.elem).max(1);
    if let Some(n) = shape.len {
        let len = lo.constant(FTy::U64, n as i128);
        return Elements { data: addr, len, size };
    }
    let data = lo.load(FTy::Ptr, addr);
    let at = lo.field_addr_at(addr, VEC_LEN_OFFSET);
    let len = lo.load(FTy::U64, at);
    Elements { data, len, size }
}

/// Address of item `i`: counted from the front, behind the `..` from the end.
fn item_addr(lo: &mut Lower, all: &Elements, i: usize, count: usize, rest: &Option<Rest>) -> Val {
    let index = match rest {
        Some(r) if i >= r.at => {
            let back = lo.constant(FTy::U64, (count - i) as i128);
            lo.push(FTy::U64, Op::Bin(crate::fir::BinOp::Sub, all.len, back))
        }
        _ => lo.constant(FTy::U64, i as i128),
    };
    lo.elem_addr(all.data, all.size, index, FTy::U64)
}

/// Length test first, then the refutable items.
pub(crate) fn test(lo: &mut Lower, addr: Val, pat: &Pattern, fail: BlockId) -> Option<()> {
    let Pattern::Seq { items, rest, shape: Some(shape), .. } = pat else { return Some(()) };
    let all = elements(lo, addr, shape);
    if shape.len.is_none() && !(rest.is_some() && items.is_empty()) {
        let op = if rest.is_some() { CmpOp::Ge } else { CmpOp::Eq };
        crate::lower_match::require_cmp(lo, op, FTy::U64, all.len, items.len() as i128, fail);
    }
    for (i, item) in items.iter().enumerate() {
        if !item.is_irrefutable() {
            let at = item_addr(lo, &all, i, items.len(), rest);
            crate::lower_match::emit_sub_test(lo, at, item, &shape.elem, fail)?;
        }
    }
    Some(())
}

/// `..name`: the elements in the middle, as a sub-array or a view of the `Vec`.
fn rest_addr(lo: &mut Lower, all: &Elements, rest: &Rest, count: usize, shape: &SeqShape) -> Val {
    let at = lo.constant(FTy::U64, rest.at as i128);
    let start = lo.elem_addr(all.data, all.size, at, FTy::U64);
    if shape.len.is_some() {
        return start;
    }
    let taken = lo.constant(FTy::U64, count as i128);
    let len = lo.push(FTy::U64, Op::Bin(crate::fir::BinOp::Sub, all.len, taken));
    // {ptr, len, cap = 0}: a view does not own its elements
    let view = lo.alloca(24, 8);
    lo.store(FTy::Ptr, view, start);
    let len_at = lo.field_addr_at(view, VEC_LEN_OFFSET);
    lo.store(FTy::U64, len_at, len);
    let cap_at = lo.field_addr_at(view, 2 * VEC_LEN_OFFSET);
    let zero = lo.constant(FTy::U64, 0);
    lo.store(FTy::U64, cap_at, zero);
    view
}

pub(crate) fn bind(lo: &mut Lower, addr: Val, pat: &Pattern) {
    let Pattern::Seq { items, rest, shape: Some(shape), .. } = pat else { return };
    if pat.binds().is_none() {
        return;
    }
    let all = elements(lo, addr, shape);
    for (i, item) in items.iter().enumerate() {
        if item.binds().is_some() {
            let at = item_addr(lo, &all, i, items.len(), rest);
            crate::lower_match::bind_pattern(lo, at, item, &shape.elem);
        }
    }
    if let Some(r) = rest {
        if let Some((name, _)) = &r.name {
            let at = rest_addr(lo, &all, r, items.len(), shape);
            lo.declare(name, at);
        }
    }
}
