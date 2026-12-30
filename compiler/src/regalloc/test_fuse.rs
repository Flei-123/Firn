//! `and` + compare with zero + branch is one `test`: the flags of the `and` decide the jump.

use super::*;

pub(super) struct AndTest {
    pub(super) and_at: usize,
    pub(super) x: Val,
    pub(super) y: Val,
}

fn compared_with_zero(ra: &Ra, last: &Inst) -> Option<(Val, FTy)> {
    let Op::Cmp { op: CmpOp::Eq | CmpOp::Ne, ty, a, b } = &last.op else { return None };
    if ty.is_float() {
        return None;
    }
    match (ra.a.imm(*a), ra.a.imm(*b)) {
        (None, Some(0)) => Some((*a, *ty)),
        (Some(0), None) => Some((*b, *ty)),
        _ => None,
    }
}

/// Is the `and` in front of the comparison only there to decide the branch?
pub(super) fn and_test(ra: &Ra, b: &Block) -> Option<AndTest> {
    if !cmp_br_mergeable(ra, b) || std::env::var_os("FIRN_NO_TESTFUSE").is_some() {
        return None;
    }
    let cmp_at = b.insts.len() - 1;
    let (value, ty) = compared_with_zero(ra, &b.insts[cmp_at])?;
    let and_at = b.insts[..cmp_at].iter().rposition(|i| !matches!(i.op, Op::Copy { .. }))?;
    let and = &b.insts[and_at];
    let Op::Bin(BinOp::And, x, y) = and.op else { return None };
    if and.dst != Some(value) || and.ty != ty || !matches!(ty.bits(), 8 | 32 | 64) {
        return None;
    }
    let rest = &b.insts[and_at + 1..cmp_at];
    let reads_here = b.insts[and_at + 1..].iter().filter(|i| uses_value(&i.op, value)).count();
    let block_local = ra.foreign_reads.get(value as usize).copied() == Some(0);
    let single_reader = ra.read.get(value as usize).copied() == Some(1)
        || (block_local && reads_here == 1 && !rest.iter().any(|i| i.dst == Some(value)));
    let plain = |v: Val| !ra.f.is_secret(v) && ra.a.cell(v).is_none();
    if !single_reader || ra.a.alias.contains_key(&value) || !plain(value) || !plain(x) || !plain(y) {
        return None;
    }
    if (and_at..=cmp_at).any(|ii| ra.a.call_saves.contains_key(&(b.id as usize, ii))) {
        return None;
    }
    // The operands are read behind the phi copies, so no copy may write one of their places.
    let places: Vec<Loc> = [x, y].iter().filter(|v| ra.a.imm(**v).is_none()).map(|v| ra.a.place(*v)).collect();
    let untouched = rest.iter().all(|c| match (&c.op, c.dst) {
        (_, Some(d)) if d == x || d == y => false,
        (Op::Copy { src }, Some(d)) if ra.a.imm(*src).is_none() && ra.a.loc(*src) == ra.a.loc(d) => true,
        (_, Some(d)) => !places.contains(&ra.a.loc(d)),
        _ => false,
    });
    untouched.then_some(AndTest { and_at, x, y })
}

pub(super) fn emit_and_test(e: &mut Emitter, ra: &Ra, t: &AndTest, bits: u32) {
    // `test` takes an immediate only as its second operand and at most one from memory.
    let (x, y) = if ra.a.imm(t.x).is_some() { (t.y, t.x) } else { (t.x, t.y) };
    let mut left = ra.opnd_w(x, bits);
    let mut right = ra.opnd_w(y, bits);
    if left.contains('[') && !right.contains('[') && ra.a.imm(y).is_none() {
        std::mem::swap(&mut left, &mut right);
    }
    let wide_imm = ra.a.imm(y).is_some_and(|k| i32::try_from(k).is_err());
    if ra.a.imm(x).is_some() || (left.contains('[') && right.contains('[')) || wide_imm {
        ra.load_full(e, "rax", x);
        ra.load_full(e, "rcx", y);
        e.line(&format!("test {}, {}", rn("rax", bits), rn("rcx", bits)));
    } else {
        e.line(&format!("test {}, {}", left, right));
    }
}

/// The instruction of a block that `emit_cmp_br` swallows: a folded load or `and`.
pub(super) fn absorbed_by_branch(ra: &Ra, b: &Block) -> Option<usize> {
    cmp_load_fold(ra, b).map(|fold| fold.load_at).or_else(|| and_test(ra, b).map(|t| t.and_at))
}
