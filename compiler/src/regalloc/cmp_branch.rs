// SPDX-License-Identifier: MPL-2.0
//! Compare-and-branch fusion and condition code helpers.

use super::*;

/// TEMPO 15 -- the fusion wants the comparison LAST. After phi elimination
/// the latch of a loop reads `cmp; copy; copy; brcond`: the copies of the
/// phi edges stand between, and the bool is materialized (`setcc`, `movzx`,
/// `test`, `jnz` -- five instructions instead of two). Measured in
/// `l3_huffman` of the MP3 decoder, in every loop of it.
///
/// A copy emits `mov`/`movss`/`movaps` only (never an instruction that
/// writes the flags), so the comparison may go behind the copies when none
/// of them writes a place the comparison reads -- checked on the PLACES
/// (registers, frame slots), not only the values, because a copy's target
/// may share a register with an operand whose life ends at the comparison.
/// Integer comparisons only: a float operand may sit in a handover register
/// that a float copy uses as scratch.
pub(super) fn cmp_behind_copies(ra: &Ra, b: &Block) -> Option<Block> {
    if std::env::var_os("FIRN_NO_CMPSINK").is_some() {
        return None;
    }
    let cond = match &b.term {
        Term::BrCond { cond, .. } => *cond,
        _ => return None,
    };
    let c = b.insts.iter().rposition(|i| i.dst == Some(cond))?;
    if c + 1 >= b.insts.len() {
        return None; // already last
    }
    let (x, y) = match &b.insts[c].op {
        Op::Cmp { ty, a, b, .. } if !ty.is_float() => (*a, *b),
        _ => return None,
    };
    if ra.read.get(cond as usize).copied().unwrap_or(2) != 1 || ra.f.is_secret(cond) {
        return None;
    }
    let tail = &b.insts[c + 1..];
    if !tail.iter().all(|i| matches!(i.op, Op::Copy { .. })) {
        return None;
    }
    let mut places = Vec::new();
    for v in [x, y] {
        if ra.a.imm(v).is_some() {
            continue;
        }
        if ra.a.alias.contains_key(&v) || ra.a.cell(v).is_some() || ra.a.frame_addr.contains_key(&v)
            || ra.fp_hand.contains_key(&v) || ra.offset.contains_key(&v)
        {
            return None;
        }
        places.push(ra.a.loc(v));
    }
    for i in tail {
        let d = i.dst?;
        if d == x || d == y {
            return None;
        }
        if let Op::Copy { src } = &i.op {
            if *src == cond {
                return None;
            }
            if ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() && ra.a.loc(*src) == ra.a.loc(d) {
                continue;
            }
        }
        if places.iter().any(|p| *p == ra.a.loc(d)) {
            return None;
        }
    }
    let mut nb = b.clone();
    let cmp = nb.insts.remove(c);
    nb.insts.push(cmp);
    Some(nb)
}

/// Can the block be emitted as `cmp` + conditional jump? (See the
/// conditions in `emit_block`.) A function of its own since TEMPO 11, because
/// the loop rotation asks the same question for the TARGET block of a `jmp`.
pub(super) fn cmp_br_mergeable(ra: &Ra, b: &Block) -> bool {
    match (&b.term, b.insts.last()) {
        (Term::BrCond { cond, .. }, Some(last)) => {
            matches!(last.op, Op::Cmp { .. })
                && last.dst == Some(*cond)
                && ra.read.get(*cond as usize).copied().unwrap_or(2) == 1
                && !ra.f.is_secret(*cond)
                // ROUND XMM3: `==`/`!=` on floating-point numbers needs after the
                // comparison still the parity correction for NaN. That does
                // not fit between comparison and jump, so no merging
                // happens here.
                && !matches!(&last.op,
                    Op::Cmp { op: CmpOp::Eq, ty, .. } if ty.is_float())
                && !matches!(&last.op,
                    Op::Cmp { op: CmpOp::Ne, ty, .. } if ty.is_float())
        }
        _ => false,
    }
}

/// `cmp` and conditional jump in one: the comparison of the last instruction
/// of the block sets the flags, the terminator reads them immediately.
pub(super) struct CmpLoadFold {
    pub(super) load_at: usize,
    pub(super) value: Val,
    pub(super) addr: Val,
    pub(super) loc: crate::fir::Loc,
}

pub(super) fn address_registers(ra: &Ra, addr: Val) -> Option<Vec<&'static str>> {
    if let Some(a) = ra.offset.get(&addr) {
        return Some(std::iter::once(a.base).chain(a.index.map(|(r, _)| r)).collect());
    }
    if ra.a.frame_addr.contains_key(&addr) {
        return Some(Vec::new());
    }
    match ra.a.place(addr) {
        Loc::Reg(r) => Some(vec![r]),
        Loc::Slot(_) => None,
    }
}

pub(super) fn uses_value(op: &Op, v: Val) -> bool {
    let mut buf = Vec::new();
    op.uses(&mut buf);
    buf.contains(&v)
}

pub(super) fn cmp_load_fold(ra: &Ra, b: &Block) -> Option<CmpLoadFold> {
    if !cmp_br_mergeable(ra, b) || std::env::var_os("FIRN_NO_CMPLOAD").is_some() {
        return None;
    }
    let cmp_at = b.insts.len() - 1;
    let (ty, x, y) = match &b.insts[cmp_at].op {
        Op::Cmp { ty, a, b, .. } => (*ty, *a, *b),
        _ => return None,
    };
    let load_at = b.insts[..cmp_at].iter().rposition(|i| !matches!(i.op, Op::Copy { .. }))?;
    let load = &b.insts[load_at];
    let (addr, value) = match (&load.op, load.dst) {
        (Op::Load { addr }, Some(d)) => (*addr, d),
        _ => return None,
    };
    let other = match (x == value, y == value) {
        (true, false) => y,
        (false, true) => x,
        _ => return None,
    };
    if load.ty != ty || ty.is_float() || !matches!(ty.bits(), 8 | 32 | 64) {
        return None;
    }
    let other_ready = ra.a.imm(other).is_some() || (matches!(ra.a.place(other), Loc::Reg(_)) && ra.a.cell(other).is_none());
    let plain_addr = ra.a.imm(addr).is_none() && ra.a.cell(addr).is_none() && !ra.a.alias.contains_key(&addr);
    let reads_here = b.insts[load_at + 1..].iter().filter(|i| uses_value(&i.op, value)).count();
    let redefined = b.insts[load_at + 1..].iter().any(|i| i.dst == Some(value));
    let block_local = ra.foreign_reads.get(value as usize).copied() == Some(0);
    let single_reader = ra.read.get(value as usize).copied() == Some(1) || (block_local && reads_here == 1 && !redefined);
    let plain_value = single_reader
        && !ra.f.is_secret(value)
        && !ra.a.alias.contains_key(&value)
        && (load_at..=cmp_at).all(|ii| !ra.a.call_saves.contains_key(&(b.id as usize, ii)));
    if !other_ready || !plain_addr || !plain_value {
        return None;
    }
    let regs = address_registers(ra, addr)?;
    let copies_clear = b.insts[load_at + 1..cmp_at].iter().all(|c| match (&c.op, c.dst) {
        (Op::Copy { src }, Some(d)) if ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() && ra.a.loc(*src) == ra.a.loc(d) => true,
        (_, Some(d)) if !ra.a.alias.contains_key(&d) && ra.a.cell(d).is_none() => {
            !matches!(ra.a.place(d), Loc::Reg(r) if regs.contains(&r))
        }
        _ => false,
    });
    copies_clear.then_some(CmpLoadFold { load_at, value, addr, loc: load.loc })
}

/// `ucomis*` sets CF/ZF like an UNSIGNED comparison; for `<`/`<=` the operands are swapped, instead
/// of calculating with the parity bit afterwards. It only reads: an operand in a register stays there.
pub(super) fn emit_float_flags(e: &mut Emitter, ra: &Ra, op: CmpOp, ty: FTy, a: Val, b: Val) {
    let single = ty == FTy::F32;
    let (first, second) = if matches!(op, CmpOp::Lt | CmpOp::Le) { (b, a) } else { (a, b) };
    let mut left = ra.fpo(first, single);
    if !is_xmm(&left) {
        ra.fp_into(e, "xmm0", first, single);
        left = "xmm0".to_string();
    }
    e.line(&format!("{} {}, {}", if single { "ucomiss" } else { "ucomisd" }, left, ra.fpo(second, single)));
}

pub(super) fn emit_cmp_br(e: &mut Emitter, ra: &Ra, b: &Block, next: Option<BlockId>) -> Result<(), String> {
    let f = ra.f;
    let last = b.insts.last().ok_or("internal error: empty block at cmp+jcc")?;
    let (op, oty, a, bb) = match &last.op {
        Op::Cmp { op, ty, a, b } => (*op, *ty, *a, *b),
        _ => return Err("internal error: cmp+jcc without comparison".to_string()),
    };
    let (then_bb, else_bb) = match &b.term {
        Term::BrCond { then_bb, else_bb, .. } => (*then_bb, *else_bb),
        _ => return Err("internal error: cmp+jcc without brcond".to_string()),
    };
    // ROUND XMM3: floating point sets the flags with `ucomis*`, otherwise
    // everything else applies unchanged.
    if oty.is_float() {
        emit_float_flags(e, ra, op, oty, a, bb);
        let jcc = match op {
            CmpOp::Eq => "je",
            CmpOp::Ne => "jne",
            CmpOp::Lt | CmpOp::Gt => "ja",
            CmpOp::Le | CmpOp::Ge => "jae",
        };
        if next == Some(else_bb) {
            e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
        } else if next == Some(then_bb) {
            e.line(&format!("{} {}", jcc_inverse(jcc), block_label(&f.name, else_bb)));
        } else {
            e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
            e.line(&format!("jmp {}", block_label(&f.name, else_bb)));
        }
        return Ok(());
    }
    let bits = oty.bits().max(8);
    let folded = cmp_load_fold(ra, b).map(|fold| {
        e.loc_at(fold.loc);
        (fold.value, format!("{} {}", size_word(bits), ra.addr_mem(e, fold.addr)))
    });
    let operand = |v: Val| match &folded {
        Some((d, mem)) if *d == v => mem.clone(),
        _ => ra.opnd_w(v, bits),
    };
    let oa = operand(a);
    let ob = operand(bb);
    let mut op = op;
    if imm_left_swappable(ra, a, bb, &ob) {
        op = swap_cmp(op);
        if oa == "0" && !ob.contains('[') {
            e.line(&format!("test {}, {}", ob, ob));
        } else {
            e.line(&format!("cmp {}, {}", ob, oa));
        }
    } else if ra.a.imm(a).is_some() || (oa.contains('[') && ob.contains('[')) {
        ra.load_full(e, "rax", a);
        e.line(&format!("cmp {}, {}", rn("rax", bits), ob));
    } else {
        e.line(&format!("cmp {}, {}", oa, ob));
    }
    let jcc = match (op, oty.signed()) {
        (CmpOp::Eq, _) => "je",
        (CmpOp::Ne, _) => "jne",
        (CmpOp::Lt, true) => "jl",
        (CmpOp::Lt, false) => "jb",
        (CmpOp::Le, true) => "jle",
        (CmpOp::Le, false) => "jbe",
        (CmpOp::Gt, true) => "jg",
        (CmpOp::Gt, false) => "ja",
        (CmpOp::Ge, true) => "jge",
        (CmpOp::Ge, false) => "jae",
    };
    if next == Some(else_bb) {
        e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
    } else if next == Some(then_bb) {
        e.line(&format!("{} {}", jcc_inverse(jcc), block_label(&f.name, else_bb)));
    } else {
        e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
        e.line(&format!("jmp {}", block_label(&f.name, else_bb)));
    }
    Ok(())
}

pub(super) fn imm_left_swappable(ra: &Ra, a: Val, b: Val, ob: &str) -> bool {
    ra.a.imm(a).is_some()
        && ra.a.imm(b).is_none()
        && (!ob.contains('[') || ob.contains("ptr"))
        && std::env::var_os("FIRN_NO_CMPSWAP").is_none()
}

pub(super) fn swap_cmp(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Lt => CmpOp::Gt,
        CmpOp::Gt => CmpOp::Lt,
        CmpOp::Le => CmpOp::Ge,
        CmpOp::Ge => CmpOp::Le,
        o => o,
    }
}

/// The counter jump (fallthrough optimization: target and fallthrough swap).
pub(super) fn jcc_inverse(jcc: &str) -> &'static str {
    match jcc {
        "je" => "jne",
        "jne" => "je",
        "jl" => "jge",
        "jge" => "jl",
        "jb" => "jae",
        "jae" => "jb",
        "jle" => "jg",
        "jg" => "jle",
        "jbe" => "ja",
        "ja" => "jbe",
        _ => unreachable!("unknown jump {}", jcc),
    }
}
