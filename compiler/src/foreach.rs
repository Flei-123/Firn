// SPDX-License-Identifier: MPL-2.0
//! **Sequences under `for`** (arrays, `Vec[T]`, `str`): the intrinsic `__each_len` and
//! the element access of the hidden loop counter. The loops themselves are built by
//! `forloop/`, which decides how a source is walked.
//!
//! `x` in `for x in v` is a COPY of the element; a `str` yields its bytes. The hidden
//! index, and ONLY it (`__each#..`), may index a `Vec` or `str`: `v[i]` written by hand
//! stays an error, because this element access has no bounds check. Do not push to or
//! clear the sequence inside the body.
//!
//! The second half is the slice sugar of `Vec[T]` (r728, r738).

use crate::ast::*;
use crate::diag::Span;
use crate::fir::{BinOp as FBin, FTy, Op, Val};
use crate::lower::Lower;
use crate::parser::Parser;
use crate::sema::Checker;
use crate::types::Type;

/// The hidden intrinsic: the length of an array.
pub(crate) const LEN: &str = "__each_len";

/// Name prefix of the hidden loop counter (`__each#L_C`).
pub(crate) const HIDDEN: &str = "__each#";

/// Offsets of the two words every walkable sequence starts with: the data
/// pointer at 0 and the length at 8 (`Vec`: ptr, len, cap; `str`: p, n).
const PTR_OFF: u64 = 0;
const LEN_OFF: u64 = 8;

/// Is `t` a sequence that `for x in s` can walk besides an array: a `Vec[T]`
/// instance or a `str`-shaped view? Returns the struct index (also behind
/// one reference).
pub(crate) fn seq_struct(tcx: &crate::types::TypeCtx, t: &Type) -> Option<usize> {
    let t = match t {
        Type::Ptr { inner, .. } => &**inner,
        other => other,
    };
    let sidx = match t {
        Type::Struct(i) => *i,
        _ => return None,
    };
    let sd = tcx.structs.get(sidx)?;
    let word = |name: &str, off: u64| sd.field(name).map(|f| f.offset == off).unwrap_or(false);
    if crate::strtype::is_str_like(t) || crate::textloop::is_byte_view(tcx, sidx) {
        return Some(sidx);
    }
    let vec_like = sd.name.starts_with("Vec__")
        && sd.fields.len() == 3
        && word("ptr", PTR_OFF)
        && word("len", LEN_OFF)
        && word("cap", 16);
    if vec_like {
        Some(sidx)
    } else {
        None
    }
}

/// Field names of the two words: `str` calls them `p`/`n`, `Vec` `ptr`/`len`.
fn word_names(tcx: &crate::types::TypeCtx, sidx: usize) -> (&'static str, &'static str) {
    if tcx.structs[sidx].field("ptr").is_some() {
        ("ptr", "len")
    } else {
        ("p", "n")
    }
}

/// The element type of a sequence for the checker: `u8` for a `str`, the type
/// argument for a `Vec[T]`.
pub(crate) fn seq_elem(ck: &mut Checker, t: &Type) -> Option<Type> {
    let sidx = seq_struct(&ck.tcx, t)?;
    if crate::strtype::is_str_like(&Type::Struct(sidx)) || crate::textloop::is_byte_view(&ck.tcx, sidx) {
        return Some(Type::U8);
    }
    let name = ck.tcx.structs[sidx].name.clone();
    let inst = crate::sema_generic::instantiation(&name)?;
    if inst.base != "Vec" || inst.args.len() != 1 {
        return None;
    }
    let te = inst.args[0].clone();
    let et = ck.resolve_ty(&te);
    if et.is_error() {
        None
    } else {
        Some(et)
    }
}

/// Address of the data of a sequence and its length (runtime loads).
pub(crate) fn seq_words(lo: &mut Lower, base: &Expr) -> Option<(Val, Val)> {
    let bt = lo.ty_of(base);
    let sidx = match seq_struct(&lo.info.tcx, &bt) {
        Some(i) => i,
        None => return lo.ice(base.span, "walking something that is not a sequence"),
    };
    let baddr = match &bt {
        Type::Ptr { .. } => lo.lower_expr(base)?,
        _ => lo.lower_addr(base)?,
    };
    let (pn, ln) = word_names(&lo.info.tcx, sidx);
    let pa = lo.field_addr(baddr, sidx, pn, base.span)?;
    let la = lo.field_addr(baddr, sidx, ln, base.span)?;
    let data = lo.load(FTy::Ptr, pa);
    let len = lo.load(FTy::U64, la);
    Some((data, len))
}

/// `// HOOK foreach` in `sema::Checker::call` -- the type of `__each_len(a)`.
pub(crate) fn hook_call(ck: &mut Checker, name: &str, args: &[Expr], espan: Span) -> Option<Type> {
    if name != LEN {
        return None;
    }
    if args.len() != 1 {
        return Some(Type::Error);
    }
    let t = ck.expr(&args[0], None);
    if crate::textloop::walks_characters(&t) {
        crate::textloop::require_runtime(ck, args[0].span);
    }
    if seq_struct(&ck.tcx, &t).is_some() {
        return Some(Type::Usize);
    }
    let arr = match &t {
        Type::Array(..) => true,
        Type::Ptr { inner, .. } => matches!(**inner, Type::Array(..)),
        Type::Error => return Some(Type::Error),
        _ => false,
    };
    if !arr {
        ck.dg.error_note(
            args[0].span,
            format!("'for ... in' needs an array, found {}", ck.tcx.name_of(&t)),
            "`for` walks a range, an array, a `Vec`, a `str`, or a value with `next` or `iter`",
        );
        let _ = espan;
        return Some(Type::Error);
    }
    Some(Type::Usize)
}

/// The length behind the type of the array expression.
fn length_of(t: &Type) -> Option<u64> {
    match t {
        Type::Array(_, n) => Some(*n),
        Type::Ptr { inner, .. } => match &**inner {
            Type::Array(_, n) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}

/// Hook from `lower::lower_call`: the length is a constant.
pub(crate) fn lower_call(lo: &mut Lower, args: &[Expr], span: Span) -> Option<Option<Val>> {
    if args.len() != 1 {
        return lo.ice(span, "__each_len with wrong arity");
    }
    if seq_struct(&lo.info.tcx, &lo.ty_of(&args[0])).is_some() {
        let (data, len) = seq_words(lo, &args[0])?;
        if crate::textloop::walks_characters(&lo.ty_of(&args[0])) {
            return Some(Some(crate::textloop::lower_count(lo, data, len)));
        }
        return Some(Some(len));
    }
    let n = match length_of(&lo.ty_of(&args[0])) {
        Some(n) => n,
        None => return lo.ice(span, "__each_len of something that is not an array"),
    };
    Some(Some(lo.constant(FTy::U64, n as i128)))
}

// ------------------------------------------------------------ Vec slice (r728)

/// Name of the slice method (the sugar `v[a:b]` of the parser).
const SLICE: &str = "slice";

/// `&v[a..b]`: the view is a value, so it is bound in front of the statement
/// (like the postfix `?`) and its address is taken.
pub(crate) fn hold_slice(p: &mut Parser, e: Expr, amp: Span) -> Expr {
    let slice = |n: &str| n.strip_prefix(crate::impls::P_CALL).is_some_and(|m| m == SLICE || m == crate::parser::SLICE_STEP);
    if !matches!(&e.kind, ExprKind::Call(name, _, _) if slice(name)) {
        return e;
    }
    if p.stmt_depth == 0 || p.no_q > 0 {
        p.dg.error_note(amp, "'&' of a slice is not allowed here", "bind the slice with 'let' first");
        return e;
    }
    let tmp = format!("__v#{}_{}", amp.line, amp.col);
    let span = e.span;
    p.qpend.push((tmp.clone(), e, None));
    p.mk(span, ExprKind::Ident(tmp))
}

thread_local! {
    /// Element type per `Vec__..` struct, noted by the type check for the
    /// lowering of `v[a:b]` (the lowering cannot resolve type expressions).
    static SLICE_ELEM: std::cell::RefCell<crate::fx::HashMap<String, Type>> =
        std::cell::RefCell::new(crate::fx::HashMap::default());
    /// r738: per `Vec__..` struct: does the element type hold GC pointers, and
    /// the root raster (`sizeof::type_raster`) -- for the copies of the slice sugar.
    static SLICE_GC: std::cell::RefCell<crate::fx::HashMap<String, (bool, u64)>> =
        std::cell::RefCell::new(crate::fx::HashMap::default());
}

pub(crate) fn slice_reset() {
    SLICE_ELEM.with(|m| m.borrow_mut().clear());
    SLICE_GC.with(|m| m.borrow_mut().clear());
}

/// Type check of `v[a:b]` on a Vec: checks the two bounds as `i64`, notes the
/// element type for the lowering, yields the Vec type itself (a view).
pub(crate) fn check_vec_slice(ck: &mut Checker, recv_t: Type, args: &[Expr]) -> Type {
    for a in &args[1..] {
        let _ = ck.expr(a, Some(&Type::I64));
    }
    let sidx = match seq_struct(&ck.tcx, &recv_t) {
        Some(i) => i,
        None => return Type::Error,
    };
    if let Some(et) = seq_elem(ck, &recv_t) {
        let name = ck.tcx.structs[sidx].name.clone();
        let holds = crate::sizeof::type_has_gc(ck, &et);
        let rast = crate::sizeof::type_raster(ck, &et);
        SLICE_GC.with(|m| m.borrow_mut().insert(name.clone(), (holds, rast)));
        SLICE_ELEM.with(|m| m.borrow_mut().insert(name, et));
    }
    Type::Struct(sidx)
}

/// r738: the further slice sugar of a `Vec[T]` (no methods of that name exist).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum VecSugar {
    /// `v[a:b:c]` = `v.slice_step(a, b, c)`: a new owning Vec.
    Step,
    /// `v.copy()`: a new owning Vec (also of a view).
    Copy,
    /// `v[a:b] = w` = `v.slice_assign(a, b, w)`.
    Assign,
    /// r744: `v[a:b:c] = w` = `v.slice_assign(a, b, c, flags, w)`.
    AssignStep,
}

pub(crate) fn vec_sugar(tcx: &crate::types::TypeCtx, fns: &crate::fx::HashMap<String, crate::sema::FnSig>, name: &str, recv: &Type, nargs: usize) -> Option<VecSugar> {
    let m = crate::impls::method_name(name)?;
    let k = match (m, nargs) {
        (crate::parser::SLICE_STEP, 5) => VecSugar::Step,
        ("copy", 1) => VecSugar::Copy,
        (crate::parser::SLICE_ASSIGN, 4) => VecSugar::Assign,
        (crate::parser::SLICE_ASSIGN, 6) => VecSugar::AssignStep,
        _ => return None,
    };
    let sidx = seq_struct(tcx, recv)?;
    if !tcx.structs[sidx].name.starts_with("Vec__") {
        return None;
    }
    if crate::impls::target_of(tcx, fns, m, recv).is_some() {
        return None;
    }
    Some(k)
}

/// Type check of the r738 sugar: bounds `i64`; Step/Copy yield the Vec type,
/// Assign yields `void` (the right side must be the same Vec type).
pub(crate) fn check_vec_sugar(ck: &mut Checker, kind: VecSugar, recv_t: Type, args: &[Expr]) -> Type {
    let n_bounds = match kind {
        VecSugar::Step => 4,
        VecSugar::Copy => 0,
        VecSugar::Assign => 2,
        VecSugar::AssignStep => 4,
    };
    for a in &args[1..1 + n_bounds] {
        let _ = ck.expr(a, Some(&Type::I64));
    }
    // notes the element type and the GC facts
    let vt = check_vec_slice(ck, recv_t, &[args[0].clone()]);
    if kind == VecSugar::Assign || kind == VecSugar::AssignStep {
        let ri = if kind == VecSugar::Assign { 3 } else { 5 };
        let want = vt.clone();
        let got = ck.expr(&args[ri], Some(&want));
        if !got.is_error() && crate::foreach::seq_struct(&ck.tcx, &got) != crate::foreach::seq_struct(&ck.tcx, &want) {
            ck.dg.error(args[ri].span, "the right side of a slice assignment must be a Vec of the same element type".to_string());
        }
        return Type::Void;
    }
    vt
}

/// Lowers the r738 sugar.
pub(crate) fn lower_vec_sugar(
    lo: &mut Lower,
    kind: VecSugar,
    args: &[Expr],
    dest: Option<Val>,
    span: Span,
) -> Option<Option<Val>> {
    let recv = &args[0];
    let bt = lo.ty_of(recv);
    let sidx = seq_struct(&lo.info.tcx, &bt)?;
    let ename = lo.info.tcx.structs[sidx].name.clone();
    let et = SLICE_ELEM.with(|m| m.borrow().get(&ename).cloned());
    let (holds, rast) = SLICE_GC.with(|m| m.borrow().get(&ename).copied()).unwrap_or((false, 0));
    let esz0 = match et {
        Some(t) => lo.info.tcx.size_of(&t).max(1),
        None => return lo.ice(span, "slice: element type not recorded by the type check"),
    };
    let esz = lo.constant(FTy::U64, esz0 as i128);
    if kind == VecSugar::Assign || kind == VecSugar::AssignStep {
        let baddr = match &bt {
            Type::Ptr { .. } => lo.lower_expr(recv)?,
            _ => lo.lower_addr(recv)?,
        };
        let a = lo.lower_expr(&args[1])?;
        let b = lo.lower_expr(&args[2])?;
        let (c, flags, ri) = if kind == VecSugar::Assign {
            (lo.constant(FTy::I64, 1), lo.constant(FTy::I64, 0), 3)
        } else {
            (lo.lower_expr(&args[3])?, lo.lower_expr(&args[4])?, 5)
        };
        let (sdata, slen) = seq_words(lo, &args[ri])?;
        // {old_root, new_root, new_bytes}: set when the buffer moved (GC roots follow)
        let info = lo.alloca(24, 8);
        let mut cargs = vec![baddr, esz, a, b];
        let name = if kind == VecSugar::Assign {
            cargs.push(flags);
            "vec__vec_splice_raw"
        } else {
            cargs.push(c);
            cargs.push(flags);
            "vec__vec_splice_step_raw"
        };
        cargs.extend([sdata, slen, info]);
        lo.push_void(FTy::Void, Op::Call { name: name.to_string(), args: cargs });
        if holds && lo.info.fns.contains_key("gc_root_add") && lo.info.fns.contains_key("gc_root_del") {
            let old = lo.load(FTy::U64, info);
            lo.push_void(FTy::Void, Op::Call { name: "gc_root_del".to_string(), args: vec![old] });
            let na = lo.ptradd_const(info, 8);
            let np = lo.load(FTy::U64, na);
            let ba = lo.ptradd_const(info, 16);
            let bytes = lo.load(FTy::U64, ba);
            let r = lo.constant(FTy::U64, rast as i128);
            lo.push_void(FTy::Void, Op::Call { name: "gc_root_add".to_string(), args: vec![np, bytes, r] });
        }
        return Some(None);
    }
    let (data, len) = seq_words(lo, recv)?;
    let (a, b, c, flags) = if kind == VecSugar::Step {
        let a = lo.lower_expr(&args[1])?;
        let b = lo.lower_expr(&args[2])?;
        let c = lo.lower_expr(&args[3])?;
        let f = lo.lower_expr(&args[4])?;
        (a, b, c, f)
    } else {
        (lo.constant(FTy::I64, 0), lo.constant(FTy::I64, 0), lo.constant(FTy::I64, 1), lo.constant(FTy::I64, 3))
    };
    let d = match dest {
        Some(d) => d,
        None => lo.alloca(24, 8),
    };
    lo.push_void(
        FTy::Void,
        Op::Call { name: "vec__vec_slice_step_raw".to_string(), args: vec![data, len, esz, a, b, c, flags, d] },
    );
    if holds && lo.info.fns.contains_key("gc_root_add") {
        let (pn, _) = word_names(&lo.info.tcx, sidx);
        let pa = lo.field_addr(d, sidx, pn, span)?;
        let p = lo.load(FTy::U64, pa);
        let ca = lo.field_addr(d, sidx, "cap", span)?;
        let cap = lo.load(FTy::U64, ca);
        let bytes = lo.push(FTy::U64, Op::Bin(FBin::Mul, cap, esz));
        let r = lo.constant(FTy::U64, rast as i128);
        lo.push_void(FTy::Void, Op::Call { name: "gc_root_add".to_string(), args: vec![p, bytes, r] });
    }
    Some(None)
}

/// r728: is `recv.slice(a, b)` on a `Vec[T]` WITHOUT a method of that name?
/// `Vec[T]` has no methods, so the sugar `v[a:b]` is resolved here: the
/// result is a non-owning VIEW (`Vec[T]` with `cap = 0`, same element
/// storage, Python bound rules: negative from the end, clamped). `str` and
/// `Span` keep their own `slice` method (strtype / lib).
pub(crate) fn is_vec_slice(tcx: &crate::types::TypeCtx, fns: &crate::fx::HashMap<String, crate::sema::FnSig>, name: &str, recv: &Type, nargs: usize) -> bool {
    if crate::impls::method_name(name) != Some(SLICE) || nargs != 3 {
        return false;
    }
    let sidx = match seq_struct(tcx, recv) {
        Some(i) => i,
        None => return false,
    };
    if !tcx.structs[sidx].name.starts_with("Vec__") {
        return false;
    }
    crate::impls::target_of(tcx, fns, SLICE, recv).is_none()
}

/// Clamps the Python bound `x` (I64) to `0..=n` (I64) without branches.
fn clamp_bound(lo: &mut Lower, x: Val, n: Val) -> Val {
    let c63 = lo.constant(FTy::I64, 63);
    let neg = lo.push(FTy::I64, Op::Bin(FBin::Shr, x, c63));
    let add = lo.push(FTy::I64, Op::Bin(FBin::And, n, neg));
    let x1 = lo.push(FTy::I64, Op::Bin(FBin::Add, x, add));
    let m1 = lo.push(FTy::I64, Op::Bin(FBin::Shr, x1, c63));
    let ones = lo.constant(FTy::I64, -1);
    let nm1 = lo.push(FTy::I64, Op::Bin(FBin::Xor, m1, ones));
    let x2 = lo.push(FTy::I64, Op::Bin(FBin::And, x1, nm1));
    let d = lo.push(FTy::I64, Op::Bin(FBin::Sub, n, x2));
    let m2 = lo.push(FTy::I64, Op::Bin(FBin::Shr, d, c63));
    let dm = lo.push(FTy::I64, Op::Bin(FBin::And, d, m2));
    lo.push(FTy::I64, Op::Bin(FBin::Add, x2, dm))
}

/// Lowers `v[a:b]` on a `Vec[T]` into a view written to `dest`.
pub(crate) fn lower_vec_slice(
    lo: &mut Lower,
    args: &[Expr],
    dest: Option<Val>,
    span: Span,
) -> Option<Option<Val>> {
    let recv = &args[0];
    let bt = lo.ty_of(recv);
    let sidx = seq_struct(&lo.info.tcx, &bt)?;
    let ename = lo.info.tcx.structs[sidx].name.clone();
    let et = SLICE_ELEM.with(|m| m.borrow().get(&ename).cloned());
    let esz = match et {
        Some(t) => lo.info.tcx.size_of(&t).max(1),
        None => return lo.ice(span, "slice: element type not recorded by the type check"),
    };
    let (data, len) = seq_words(lo, recv)?;
    let a0 = lo.lower_expr(&args[1])?;
    let b0 = lo.lower_expr(&args[2])?;
    let n = lo.push(FTy::I64, Op::Cast { src: len, from: FTy::U64 });
    let a = clamp_bound(lo, a0, n);
    let b = clamp_bound(lo, b0, n);
    let cnt0 = lo.push(FTy::I64, Op::Bin(FBin::Sub, b, a));
    let c63 = lo.constant(FTy::I64, 63);
    let mc = lo.push(FTy::I64, Op::Bin(FBin::Shr, cnt0, c63));
    let ones = lo.constant(FTy::I64, -1);
    let nmc = lo.push(FTy::I64, Op::Bin(FBin::Xor, mc, ones));
    let cnt = lo.push(FTy::U64, Op::Bin(FBin::And, cnt0, nmc));
    let au = lo.push(FTy::U64, Op::Cast { src: a, from: FTy::I64 });
    let ptr = lo.elem_addr(data, esz, au, FTy::U64);
    let d = match dest {
        Some(d) => d,
        None => lo.alloca(24, 8),
    };
    let (pn, ln) = word_names(&lo.info.tcx, sidx);
    let pa = lo.field_addr(d, sidx, pn, span)?;
    let la = lo.field_addr(d, sidx, ln, span)?;
    let ca = lo.field_addr(d, sidx, "cap", span)?;
    lo.store(FTy::Ptr, pa, ptr);
    lo.store(FTy::U64, la, cnt);
    let zero = lo.constant(FTy::U64, 0);
    lo.store(FTy::U64, ca, zero);
    Some(None)
}
