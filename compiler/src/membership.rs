// SPDX-License-Identifier: MPL-2.0
//! r677: `x in v` and `.len()` on fixed arrays.
//!
//! `x in v` is the method call `v.in(x)`. `in` is a keyword, so no declared
//! method can have that name: on a container the call reaches its `contains`
//! or `has` (`impls::target_of`). A fixed array has no methods, so `in` and
//! `len` are answered here.
//!
//! Twin: lib/firnc1/membership.fi.

use crate::abi::Word;
use crate::ast::{Expr, ExprKind};
use crate::diag::Span;
use crate::fir::{CmpOp, FTy, Op, Term, Val};
use crate::lexer::TokKind;
use crate::lower::Lower;
use crate::parser::Parser;
use crate::sema::Checker;
use crate::types::Type;

/// The method name behind the operator.
pub(crate) const IN: &str = "in";

/// What a container offers, in the order tried.
pub(crate) const CONTAINER_METHODS: [&str; 2] = ["contains", "has"];

/// The optional `in rhs` behind an operand, at the level of the comparisons.
pub(crate) fn parse_tail(p: &mut Parser, lhs: Expr) -> Expr {
    if !(p.at(&TokKind::KwIn) && p.cont()) {
        return lhs;
    }
    let op_span = p.span();
    p.bump();
    let rhs = p.add_expr();
    let span = Parser::join(lhs.span, rhs.span);
    let name = format!("{}{}", crate::impls::P_CALL, IN);
    p.mk(span, ExprKind::Call(name, vec![rhs, lhs], op_span))
}

/// Element type and length, also behind a reference.
fn array_of(t: &Type) -> Option<(Type, u64)> {
    let t = match t {
        Type::Ptr { inner, .. } => &**inner,
        other => other,
    };
    match t {
        Type::Array(elem, n) => Some(((**elem).clone(), *n)),
        _ => None,
    }
}

/// The result type of an array `len` / `in`, `None` for every other call.
pub(crate) fn probe(name: &str, recv: &Type, nargs: usize) -> Option<Type> {
    array_of(recv)?;
    match (crate::impls::method_name(name)?, nargs) {
        ("len", 1) => Some(Type::Usize),
        (IN, 2) => Some(Type::Bool),
        _ => None,
    }
}

/// The message for `x in v` where `v` offers no membership test.
pub(crate) fn not_a_container(method: &str, ty: &str) -> Option<String> {
    (method == IN).then(|| {
        format!("'in' needs a fixed array or a type with 'contains' or 'has', found '{}'", ty)
    })
}

pub(crate) fn check_array(ck: &mut Checker, name: &str, recv: &Type, args: &[Expr], at: Span) -> Option<Type> {
    let result = probe(name, recv, args.len())?;
    if result == Type::Bool {
        let (elem, _) = array_of(recv)?;
        ck.check_argument(IN, 1, &args[1], &elem);
        if crate::strtype::is_str_like(&elem) {
            crate::strtype::need(ck, crate::strtype::FN_EQ, IN, at);
        } else if crate::lower::scalar_fty_pub(&elem).is_none() && !elem.is_error() {
            let shown = ck.tcx.name_of(&elem);
            ck.dg.error(at, format!("'in' on an array compares with '==', which works for numbers, bool and str; found '{}'", shown));
        }
    }
    Some(result)
}

/// The lowering of an array `len` / `in`; `None` for every other call.
pub(crate) fn lower_array(lo: &mut Lower, name: &str, args: &[Expr]) -> Option<Option<Option<Val>>> {
    let recv = args.first()?;
    let m = crate::impls::method_name(name)?;
    if !matches!((m, args.len()), ("len", 1) | (IN, 2)) {
        return None;
    }
    let rt = lo.ty_of(recv);
    let (elem, n) = array_of(&rt)?;
    let base = match rt {
        Type::Ptr { .. } => lo.lower_expr(recv),
        _ => lo.lower_receiver_addr(recv),
    };
    Some(base.and_then(|base| match args.get(1) {
        None => Some(Some(lo.constant(FTy::U64, n as i128))),
        Some(x) => search(lo, x, &Seq { base, elem, n }).map(Some),
    }))
}

struct Seq {
    base: Val,
    elem: Type,
    n: u64,
}

/// The searched value, evaluated once in front of the loop.
enum Needle {
    Scalar(FTy, Val),
    Str(Vec<Val>),
}

fn str_words(lo: &mut Lower, addr: Val, size: u64) -> Option<Vec<Val>> {
    lo.load_words(addr, size, &[Word::Int, Word::Int])
}

fn needle(lo: &mut Lower, x: &Expr, elem: &Type) -> Option<Needle> {
    match crate::lower::scalar_fty_pub(elem) {
        Some(ft) => Some(Needle::Scalar(ft, lo.lower_expr(x)?)),
        None => {
            let (size, align) = lo.size_align(elem);
            let tmp = lo.alloca(size, align);
            lo.write_into(tmp, x)?;
            Some(Needle::Str(str_words(lo, tmp, size)?))
        }
    }
}

fn equals(lo: &mut Lower, addr: Val, size: u64, want: &Needle) -> Option<Val> {
    Some(match want {
        Needle::Scalar(ft, v) => {
            let a = lo.load(*ft, addr);
            lo.push(FTy::Bool, Op::Cmp { op: CmpOp::Eq, ty: *ft, a, b: *v })
        }
        Needle::Str(words) => {
            let mut args = str_words(lo, addr, size)?;
            args.extend_from_slice(words);
            lo.push(FTy::Bool, Op::Call { name: crate::strtype::FN_EQ.to_string(), args })
        }
    })
}

/// `i = 0; while i < n { if base[i] == x { break } i += 1 }`, the answer is
/// `i < n`.
fn search(lo: &mut Lower, x: &Expr, seq: &Seq) -> Option<Val> {
    let want = needle(lo, x, &seq.elem)?;
    let (size, _) = lo.size_align(&seq.elem);
    let islot = lo.alloca(8, 8);
    let zero = lo.constant(FTy::U64, 0);
    lo.store(FTy::U64, islot, zero);
    let head = lo.new_block();
    let body = lo.new_block();
    let step = lo.new_block();
    let end = lo.new_block();
    lo.set_term(Term::Br(head));

    lo.cur = head;
    let below = below_length(lo, islot, seq.n);
    lo.set_term(Term::BrCond { cond: below, then_bb: body, else_bb: end });

    lo.cur = body;
    let i = lo.load(FTy::U64, islot);
    let addr = lo.elem_addr(seq.base, size, i, FTy::U64);
    let hit = equals(lo, addr, size, &want)?;
    lo.set_term(Term::BrCond { cond: hit, then_bb: end, else_bb: step });

    lo.cur = step;
    let i = lo.load(FTy::U64, islot);
    let one = lo.constant(FTy::U64, 1);
    let next = lo.push(FTy::U64, Op::Bin(crate::fir::BinOp::Add, i, one));
    lo.store(FTy::U64, islot, next);
    lo.set_term(Term::Br(head));

    lo.cur = end;
    Some(below_length(lo, islot, seq.n))
}

fn below_length(lo: &mut Lower, islot: Val, n: u64) -> Val {
    let i = lo.load(FTy::U64, islot);
    let len = lo.constant(FTy::U64, n as i128);
    lo.push(FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: i, b: len })
}
