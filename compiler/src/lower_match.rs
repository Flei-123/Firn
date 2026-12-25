// SPDX-License-Identifier: MPL-2.0
//! Lowering of `match` and enum constructors to FIR (module `types`).
//!
//! The result is a `fir::Term::Switch` over the variant number (or over the
//! integer value) whose cases are **sorted ascending and free of duplicates**.
//! Subpatterns (nested constructors, literals, ranges, text) and guards are
//! checked as a chain of tests BEHIND the switch; whenever a candidate does not
//! fit, control moves to the next candidate of the same key and finally to the
//! catch-all chain.

use std::collections::BTreeMap;

use crate::ast::Expr;
use crate::diag::Span;
use crate::fir::{BlockId, CmpOp, FTy, Op, Term, Val};
use crate::lower::Lower;
use crate::match_pattern::{Pattern, PLAIN};
use crate::match_shape::{shape_for, shape_of_column};
use crate::sema_match::{enum_by_struct, match_info, Arm, EnumDef, MatchInfo, MatchKind, VariantDef, MATCH_PREFIX};
use crate::types::Type;

/// Range patterns up to this width are resolved into separate jump labels;
/// wider ones are checked as a comparison.
const MAX_RANGE_KEYS: i128 = 256;

pub(crate) fn is_ctor(name: &str) -> bool {
    name.contains("::")
}

pub(crate) fn is_types_call(name: &str) -> bool {
    name.starts_with(MATCH_PREFIX) || is_ctor(name)
}

fn scalar_fty(t: &Type) -> Option<FTy> {
    Some(match t {
        Type::I8 => FTy::I8,
        Type::I16 => FTy::I16,
        Type::I32 => FTy::I32,
        Type::I64 | Type::Isize => FTy::I64,
        Type::U8 => FTy::U8,
        Type::U16 => FTy::U16,
        Type::U32 | Type::Char => FTy::U32,
        Type::U64 | Type::Usize => FTy::U64,
        Type::Bool => FTy::Bool,
        Type::Ptr { .. } => FTy::Ptr,
        // Round 58: a function value is the pointer to its function record.
        Type::Fn { .. } => FTy::Ptr,
        _ => return None,
    })
}

// -------------------------------------------------------------- Constructors

/// `Enum::Variant(a, b)` — builds the value and yields its address.
pub(crate) fn lower_ctor_addr(
    lo: &mut Lower,
    e: &Expr,
    name: &str,
    args: &[Expr],
) -> Option<Val> {
    let t = lo.ty_of(e);
    let (size, align) = lo.size_align(&t);
    let slot = lo.alloca(size, align);
    write_ctor_into(lo, e, name, args, slot)?;
    Some(slot)
}

/// Writes `Enum::Variant(a, b)` straight to the address `addr`.
pub(crate) fn write_ctor_into(
    lo: &mut Lower,
    e: &Expr,
    name: &str,
    args: &[Expr],
    addr: Val,
) -> Option<()> {
    let t = lo.ty_of(e);
    let sidx = match &t {
        Type::Struct(i) => *i,
        _ => return lo.ice(e.span, "enum constructor without enum type"),
    };
    let def = match enum_by_struct(sidx) {
        Some(d) => d,
        None => return lo.ice(e.span, "enum constructor without enum"),
    };
    let vname = match name.split_once("::") {
        Some((_, v)) => v.to_string(),
        None => return lo.ice(e.span, "enum constructor without variant name"),
    };
    let v = match def.variant(&vname) {
        Some(v) => v.clone(),
        None => return lo.ice(e.span, "unknown variant in lowering"),
    };
    let tag = lo.constant(FTy::U32, v.tag);
    lo.store(FTy::U32, addr, tag);
    for (i, a) in args.iter().enumerate() {
        let off = match v.offsets.get(i) {
            Some(o) => *o,
            None => return lo.ice(a.span, "payload field without offset"),
        };
        // Layer field access <-> storage location (layout.rs, DESIGN_GOALS 8)
        let ad = lo.field_addr_at(addr, off);
        lo.write_into(ad, a)?;
    }
    Some(())
}

/// `// HOOK types` in `lower::lower_expr_stmt`.
pub(crate) fn lower_types_stmt(
    lo: &mut Lower,
    e: &Expr,
    name: &str,
    args: &[Expr],
) -> Option<()> {
    if let Some(idx) = name.strip_prefix(MATCH_PREFIX).and_then(|s| s.parse::<usize>().ok()) {
        return lower_match_into(lo, idx, e.span, None);
    }
    lower_ctor_addr(lo, e, name, args).map(|_| ())
}

// ----------------------------------------------------------- Pattern matching

/// What a case contributes to the key.
struct ArmPlan {
    /// `None` = the case qualifies for EVERY key
    keys: Option<Vec<i128>>,
    /// after the key there are still comparisons to make
    needs_test: bool,
}

fn any_key(needs_test: bool) -> ArmPlan {
    ArmPlan { keys: None, needs_test }
}

fn plan_arm(arm: &Arm, shape: Option<&EnumDef>) -> ArmPlan {
    let mut plan = plan_pattern(&arm.pat, shape);
    plan.needs_test |= arm.guard_len > 0;
    plan
}

fn plan_pattern(pat: &Pattern, shape: Option<&EnumDef>) -> ArmPlan {
    match pat {
        Pattern::Wild(_) | Pattern::Bind(..) => any_key(false),
        // Gone after the type check (match_check.rs); never reaches the lowering.
        Pattern::Const(..) | Pattern::Tuple(..) | Pattern::Struct { .. } | Pattern::Text(..) => any_key(true),
        Pattern::Seq { .. } => any_key(!pat.is_irrefutable()),
        Pattern::At { sub, .. } => plan_pattern(sub, shape),
        Pattern::Int(v, _) => ArmPlan { keys: Some(vec![*v]), needs_test: false },
        Pattern::Bool(b, _) => ArmPlan { keys: Some(vec![i128::from(*b)]), needs_test: false },
        Pattern::Range { lo, hi, inclusive, .. } => {
            let last = if *inclusive { *hi } else { *hi - 1 };
            let extent = last - *lo + 1;
            if extent > 0 && extent <= MAX_RANGE_KEYS {
                ArmPlan { keys: Some((*lo..=last).collect()), needs_test: false }
            } else {
                any_key(true)
            }
        }
        Pattern::Variant { vname, .. } if vname == PLAIN => any_key(!pat.is_irrefutable()),
        Pattern::Variant { vname, subs, .. } => {
            let tag = shape.and_then(|d| d.variant(vname)).map_or(-1, |v| v.tag);
            ArmPlan { keys: Some(vec![tag]), needs_test: subs.iter().any(|s| !s.is_irrefutable()) }
        }
        // Round GAPS: the union of the alternatives' keys. Only when every
        // alternative is decided by its key alone can the arm skip the
        // residual test -- then `1 | 2 | 7` sits in the jump table like
        // three separate arms that share one body.
        Pattern::Or(alts, _) => plan_alternatives(alts, shape),
    }
}

fn plan_alternatives(alts: &[Pattern], shape: Option<&EnumDef>) -> ArmPlan {
    if alts.iter().any(Pattern::is_irrefutable) {
        return any_key(false);
    }
    let plans: Vec<ArmPlan> = alts.iter().map(|a| plan_pattern(a, shape)).collect();
    let mut keys: Vec<i128> = Vec::new();
    for p in &plans {
        let Some(ks) = &p.keys else { return any_key(true) };
        for k in ks {
            if !keys.contains(k) {
                keys.push(*k);
            }
        }
    }
    ArmPlan { keys: Some(keys), needs_test: plans.iter().any(|p| p.needs_test) }
}

/// The value under test: where it lies, its type and the key of the switch.
struct Scrutinee {
    addr: Val,
    ty: Type,
    key: Val,
    key_fty: FTy,
}

/// Evaluates the subject once. A reference subject (`r: &T`) is matched where
/// it points to.
fn scrutinee(lo: &mut Lower, mi: &MatchInfo) -> Option<(Scrutinee, Option<EnumDef>)> {
    let subject_ty = lo.ty_of(&mi.subject);
    let (ty, reference) = match subject_ty {
        Type::Ptr { inner, .. } => (*inner, Some(lo.lower_expr(&mi.subject)?)),
        other => (other, None),
    };
    let enum_def = match &ty {
        Type::Struct(i) => enum_by_struct(*i),
        _ => None,
    };
    let is_enum = enum_def.is_some();
    let shape = enum_def.or_else(|| shape_of_column(&lo.info.tcx, &ty, mi.arms.iter().map(|a| &a.pat)));
    if let Some(ft) = scalar_fty(&ty).filter(|f| *f != FTy::Ptr) {
        let (addr, key) = match reference {
            Some(addr) => (addr, lo.load(ft, addr)),
            None => {
                let v = lo.lower_expr(&mi.subject)?;
                let (size, align) = lo.size_align(&ty);
                let slot = lo.alloca(size, align);
                lo.store(ft, slot, v);
                (slot, v)
            }
        };
        return Some((Scrutinee { addr, ty, key, key_fty: ft }, shape));
    }
    let addr = match reference {
        Some(addr) => addr,
        None if is_enum => lo.lower_addr(&mi.subject)?,
        None => lo.lower_receiver_addr(&mi.subject)?,
    };
    let (key, key_fty) = match shape.as_ref().and_then(|d| d.tag_slot.clone()) {
        Some(slot) => {
            let fty = scalar_fty(&slot.ty)?;
            (load_at(lo, addr, slot.offset, fty), fty)
        }
        None => (lo.constant(FTy::U32, 0), FTy::U32),
    };
    Some((Scrutinee { addr, ty, key, key_fty }, shape))
}

fn load_at(lo: &mut Lower, addr: Val, offset: u64, fty: FTy) -> Val {
    let at = if offset == 0 { addr } else { lo.field_addr_at(addr, offset) };
    lo.load(fty, at)
}

/// The blocks a match jumps between.
struct Blocks {
    bodies: Vec<BlockId>,
    join: BlockId,
}

pub(crate) fn lower_match_into(lo: &mut Lower, idx: usize, span: Span, value_into: Option<Val>) -> Option<()> {
    let mi: MatchInfo = match match_info(idx) {
        Some(m) => m,
        None => return lo.ice(span, "unknown pattern match"),
    };
    if mi.kind == MatchKind::Block {
        let body = mi.arms.first().map(|a| &a.body)?;
        return lo.lower_block_with_value(body, value_into);
    }
    let (subject, shape) = scrutinee(lo, &mi)?;
    let start_bb = lo.cur;

    let plans: Vec<ArmPlan> = mi.arms.iter().map(|a| plan_arm(a, shape.as_ref())).collect();
    let bodies: Vec<BlockId> = mi.arms.iter().map(|_| lo.new_block()).collect();
    let blocks = Blocks { bodies, join: lo.new_block() };

    // Collect the keys (ascending, free of duplicates)
    let mut keys: BTreeMap<i128, Vec<usize>> = BTreeMap::new();
    for (i, p) in plans.iter().enumerate() {
        if let Some(ks) = &p.keys {
            for k in ks {
                keys.entry(*k).or_default().push(i);
            }
        }
    }

    // Candidate lists per key (source text order)
    let mut cases: Vec<(i128, BlockId)> = Vec::new();
    let default_cands = candidates(&plans, None);
    let default_bb = emit_chain(lo, &mi, &subject, &plans, &default_cands, &blocks, blocks.join)?;
    for k in keys.keys().copied().collect::<Vec<_>>() {
        let cands = candidates(&plans, Some(k));
        let bb = emit_chain(lo, &mi, &subject, &plans, &cands, &blocks, default_bb)?;
        cases.push((k, bb));
    }

    if cases.is_empty() {
        lo.f.set_term(start_bb, Term::Br(default_bb));
    } else {
        let term = Term::Switch { val: subject.key, ty: subject.key_fty, cases, default: default_bb };
        lo.f.set_term(start_bb, term);
    }

    // Body of every case
    for (i, arm) in mi.arms.iter().enumerate() {
        lo.cur = blocks.bodies[i];
        lo.enter();
        bind_pattern(lo, subject.addr, &arm.pat, &subject.ty);
        let r = lo.lower_block_with_value(&arm.action(), value_into);
        lo.leave();
        r?;
        if !lo.terminated() {
            lo.set_term(Term::Br(blocks.join));
        }
    }
    lo.cur = blocks.join;
    Some(())
}

/// Cases that qualify for `key` (or for the catch-all chain).
/// After the first case without a residual check it stops — everything past
/// that is unreachable for this key.
fn candidates(plans: &[ArmPlan], key: Option<i128>) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, p) in plans.iter().enumerate() {
        let fits = match (&p.keys, key) {
            (None, _) => true,
            (Some(ks), Some(k)) => ks.contains(&k),
            (Some(_), None) => false,
        };
        if !fits {
            continue;
        }
        out.push(i);
        if !p.needs_test {
            break;
        }
    }
    out
}

fn emit_chain(
    lo: &mut Lower,
    mi: &MatchInfo,
    subject: &Scrutinee,
    plans: &[ArmPlan],
    cands: &[usize],
    blocks: &Blocks,
    fallthrough: BlockId,
) -> Option<BlockId> {
    let entry = lo.new_block();
    lo.cur = entry;
    for ai in cands {
        let (Some(arm), Some(body)) = (mi.arms.get(*ai), blocks.bodies.get(*ai).copied()) else {
            continue;
        };
        if !plans[*ai].needs_test {
            lo.set_term(Term::Br(body));
            return Some(entry);
        }
        let fail = lo.new_block();
        emit_tests(lo, subject, &arm.pat, fail)?;
        emit_guard(lo, subject, arm, body, fail)?;
        lo.cur = fail;
    }
    lo.set_term(Term::Br(fallthrough));
    Some(entry)
}

/// Ends the tests of an arm: into the body, if there is a guard only when it holds.
fn emit_guard(lo: &mut Lower, subject: &Scrutinee, arm: &Arm, body: BlockId, fail: BlockId) -> Option<()> {
    let Some((prepare, cond)) = arm.guard() else {
        lo.set_term(Term::Br(body));
        return Some(());
    };
    lo.enter();
    bind_pattern(lo, subject.addr, &arm.pat, &subject.ty);
    let value = prepare
        .iter()
        .try_for_each(|s| lo.lower_stmt(s))
        .and_then(|()| lo.lower_expr(cond));
    lo.leave();
    lo.set_term(Term::BrCond { cond: value?, then_bb: body, else_bb: fail });
    Some(())
}

/// Goes on in a new block if `cond` holds, else to `fail`.
fn require(lo: &mut Lower, cond: Val, fail: BlockId) {
    let next = lo.new_block();
    lo.set_term(Term::BrCond { cond, then_bb: next, else_bb: fail });
    lo.cur = next;
}

pub(crate) fn require_cmp(lo: &mut Lower, op: CmpOp, ty: FTy, a: Val, b: i128, fail: BlockId) {
    let k = lo.constant(ty, b);
    let c = lo.push(FTy::Bool, Op::Cmp { op, ty, a, b: k });
    require(lo, c, fail);
}

/// Residual checks of a whole arm: what the switch on the key has not decided.
/// On success control falls through in `lo.cur`, on failure it goes to `fail`.
fn emit_tests(lo: &mut Lower, subject: &Scrutinee, pat: &Pattern, fail: BlockId) -> Option<()> {
    match pat {
        Pattern::Wild(_) | Pattern::Bind(..) | Pattern::Int(..) | Pattern::Bool(..) => Some(()),
        Pattern::At { sub, .. } => emit_tests(lo, subject, sub, fail),
        Pattern::Seq { .. } => crate::match_seq::test(lo, subject.addr, pat, fail),
        Pattern::Range { lo: rlo, hi, inclusive, .. } => {
            let last = if *inclusive { *hi } else { *hi - 1 };
            require_cmp(lo, CmpOp::Ge, subject.key_fty, subject.key, *rlo, fail);
            require_cmp(lo, CmpOp::Le, subject.key_fty, subject.key, last, fail);
            Some(())
        }
        // Round GAPS: the key dispatch only knows that ONE of the
        // alternatives may match -- test each one in full (key and
        // residual), the first that holds wins.
        Pattern::Or(alts, _) => {
            let ok = lo.new_block();
            for a in alts {
                let next = lo.new_block();
                emit_key_test(lo, a, subject, next)?;
                emit_tests(lo, subject, a, next)?;
                lo.set_term(Term::Br(ok));
                lo.cur = next;
            }
            lo.set_term(Term::Br(fail));
            lo.cur = ok;
            Some(())
        }
        Pattern::Variant { vname, subs, span, .. } => {
            let v = constructor(lo, &subject.ty, vname, *span)?.1;
            emit_field_tests(lo, subject.addr, &v, subs, fail)
        }
        _ => emit_sub_test(lo, subject.addr, pat, &subject.ty, fail),
    }
}

/// Round GAPS: does the KEY of the subject fit this alternative? (For a
/// plain arm the switch on the key answers that; inside `A | B` it must be
/// asked per alternative.) Ranges check themselves in `emit_tests`.
fn emit_key_test(lo: &mut Lower, pat: &Pattern, subject: &Scrutinee, fail: BlockId) -> Option<()> {
    let want: i128 = match pat {
        Pattern::Int(v, _) => *v,
        Pattern::Bool(b, _) => i128::from(*b),
        Pattern::Variant { vname, span, .. } if vname != PLAIN => constructor(lo, &subject.ty, vname, *span)?.1.tag,
        _ => return Some(()),
    };
    require_cmp(lo, CmpOp::Eq, subject.key_fty, subject.key, want, fail);
    Some(())
}

/// The view of `ty` in which `vname` is a constructor, and that constructor.
fn constructor(lo: &mut Lower, ty: &Type, vname: &str, span: Span) -> Option<(EnumDef, VariantDef)> {
    let Some(def) = shape_for(&lo.info.tcx, ty, vname) else {
        return lo.ice(span, "constructor pattern on a type without constructors");
    };
    match def.variant(vname).cloned() {
        Some(v) => Some((def, v)),
        None => lo.ice(span, "unknown variant in lowering"),
    }
}

/// Address, type and sub-pattern of every field of the constructor `v` at `addr`.
fn fields<'a>(lo: &mut Lower, addr: Val, v: &VariantDef, subs: &'a [Pattern]) -> Vec<(Val, Type, &'a Pattern)> {
    let offsets = v.offsets.iter().copied();
    subs.iter()
        .zip(v.fields.iter().cloned().zip(offsets))
        // Layer field access <-> storage location (layout.rs)
        .map(|(sub, (ty, off))| (lo.field_addr_at(addr, off), ty, sub))
        .collect()
}

fn emit_field_tests(lo: &mut Lower, addr: Val, v: &VariantDef, subs: &[Pattern], fail: BlockId) -> Option<()> {
    for (i, sub) in subs.iter().enumerate() {
        if sub.is_irrefutable() {
            continue;
        }
        let (Some(off), Some(ty)) = (v.offsets.get(i).copied(), v.fields.get(i).cloned()) else {
            return lo.ice(sub.span(), "payload field without offset");
        };
        let at = lo.field_addr_at(addr, off);
        emit_sub_test(lo, at, sub, &ty, fail)?;
    }
    Some(())
}

/// Tests the value of type `ty` at `addr` against `pat`.
pub(crate) fn emit_sub_test(lo: &mut Lower, addr: Val, pat: &Pattern, ty: &Type, fail: BlockId) -> Option<()> {
    match pat {
        Pattern::Wild(_) | Pattern::Bind(..) => Some(()),
        Pattern::At { sub, .. } => emit_sub_test(lo, addr, sub, ty, fail),
        Pattern::Seq { .. } => crate::match_seq::test(lo, addr, pat, fail),
        Pattern::Const(_, sp) | Pattern::Tuple(_, sp) => lo.ice(*sp, "unresolved pattern"),
        Pattern::Struct { span, .. } => lo.ice(*span, "unresolved struct pattern"),
        // The parser builds `A | B` only at the top of an arm.
        Pattern::Or(_, sp) => lo.ice(*sp, "nested alternatives"),
        Pattern::Int(v, span) => {
            let Some(ft) = scalar_fty(ty) else { return lo.ice(*span, "number pattern on a non-scalar field") };
            let a = lo.load(ft, addr);
            require_cmp(lo, CmpOp::Eq, ft, a, *v, fail);
            Some(())
        }
        Pattern::Bool(v, _) => {
            let a = lo.load(FTy::Bool, addr);
            require_cmp(lo, CmpOp::Eq, FTy::Bool, a, i128::from(*v), fail);
            Some(())
        }
        Pattern::Range { lo: rlo, hi, inclusive, span } => {
            let Some(ft) = scalar_fty(ty) else { return lo.ice(*span, "range pattern on a non-scalar field") };
            let last = if *inclusive { *hi } else { *hi - 1 };
            let a = lo.load(ft, addr);
            require_cmp(lo, CmpOp::Ge, ft, a, *rlo, fail);
            require_cmp(lo, CmpOp::Le, ft, a, last, fail);
            Some(())
        }
        Pattern::Text(text, span) => {
            let (size, align) = lo.size_align(ty);
            let literal = lo.alloca(size, align);
            lo.write_str_octets(literal, ty, text, *span)?;
            let same = crate::value_eq::lower(lo, addr, literal, ty, *span)?;
            require(lo, same, fail);
            Some(())
        }
        Pattern::Variant { vname, subs, span, .. } => {
            let (def, v) = constructor(lo, ty, vname, *span)?;
            if let Some(slot) = def.tag_slot {
                let Some(ft) = scalar_fty(&slot.ty) else { return lo.ice(*span, "constructor tag without scalar type") };
                let tag = load_at(lo, addr, slot.offset, ft);
                require_cmp(lo, CmpOp::Eq, ft, tag, v.tag, fail);
            }
            emit_field_tests(lo, addr, &v, subs, fail)
        }
    }
}

/// Bindings of a pattern: every binding is the ADDRESS of the matched value
/// (enum values live in memory, bindings are immutable).
pub(crate) fn bind_pattern(lo: &mut Lower, addr: Val, pat: &Pattern, ty: &Type) {
    match pat {
        Pattern::Bind(name, _) => lo.declare(name, addr),
        Pattern::Seq { .. } => crate::match_seq::bind(lo, addr, pat),
        Pattern::At { name, sub, .. } => {
            lo.declare(name, addr);
            bind_pattern(lo, addr, sub, ty);
        }
        Pattern::Variant { vname, subs, .. } => {
            let Some(v) = shape_for(&lo.info.tcx, ty, vname).and_then(|d| d.variant(vname).cloned()) else { return };
            for (at, field, sub) in fields(lo, addr, &v, subs) {
                bind_pattern(lo, at, sub, &field);
            }
        }
        _ => {}
    }
}
