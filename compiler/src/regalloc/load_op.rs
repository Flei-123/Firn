// SPDX-License-Identifier: MPL-2.0
//! Load folding: an arithmetic instruction takes the load right before it as its memory operand.
//!
//! ```text
//!     movsd xmm14, qword ptr [r10+rdx*8]          mulsd xmm13, qword ptr [r10+rdx*8]
//!     mulsd xmm13, xmm14                    ->
//! ```
//!
//! One instruction and one register less. Only when the two instructions are ADJACENT: nothing
//! can write the memory or reuse an address register in between, so the value read is the same.
//! `FIRN_NO_LOADOP=1` switches it off.

use super::*;

/// A load and the arithmetic instruction that is its only reader.
pub(super) struct LoadOp {
    pub(super) addr: Val,
    pub(super) op: BinOp,
    pub(super) other: Val,
    /// Which operand the load is: `[addr] op other` or `other op [addr]`.
    pub(super) loaded_first: bool,
    pub(super) loaded: Val,
    pub(super) d: Val,
}

pub(super) fn commutative(op: BinOp) -> bool {
    op == BinOp::Add || int_commutative_bin(op)
}

pub(super) fn mnemonic(op: BinOp) -> Option<&'static str> {
    Some(match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::And => "and",
        BinOp::Or => "or",
        BinOp::Xor => "xor",
        BinOp::Mul => "imul",
        _ => return None,
    })
}

/// Is the result of the sum part of an address that `foldable_addresses` has already moved?
fn moved_into_address(ra: &Ra, d: Val) -> bool {
    ra.offset.contains_key(&d) || ra.skipped.contains(&d) || ra.preloader.contains_key(&d) || ra.scale.contains_key(&d)
}

fn load_and_reader(ra: &Ra, b: &Block, at: usize) -> Option<LoadOp> {
    paired(ra, b, at, |op| match op {
        Op::Bin(op, x, y) => Some((*op, *x, *y)),
        _ => None,
    })
}

/// The load at `at` and its ONLY reader, the instruction behind it that `parts` takes apart.
pub(super) fn paired(ra: &Ra, b: &Block, at: usize, parts: impl Fn(&Op) -> Option<(BinOp, Val, Val)>) -> Option<LoadOp> {
    let (load, bin) = (b.insts.get(at)?, b.insts.get(at + 1)?);
    let (Op::Load { addr }, Some(loaded)) = (&load.op, load.dst) else { return None };
    let ((op, x, y), Some(d)) = (parts(&bin.op)?, bin.dst) else { return None };
    if bin.ty != load.ty || x == y || ra.read.get(loaded as usize).copied() != Some(1) {
        return None;
    }
    let saves = |ii: usize| ra.a.call_saves.contains_key(&(b.id as usize, ii));
    if ra.a.cell(*addr).is_some()
        || ra.a.alias.contains_key(&loaded)
        || ra.a.alias.contains_key(&d)
        || moved_into_address(ra, d)
        || saves(at)
        || saves(at + 1)
    {
        return None;
    }
    let (loaded_first, other) = match (x == loaded, y == loaded) {
        (_, true) => (false, x),
        (true, _) => (true, y),
        _ => return None,
    };
    Some(LoadOp { addr: *addr, op, other, loaded_first, loaded, d })
}

/// Emits the load at `at` and the instruction behind it as one. Yields false when they stay two.
pub(super) fn fold_load(e: &mut Emitter, ra: &Ra, b: &Block, at: usize) -> Result<bool, String> {
    let Some(pair) = load_and_reader(ra, b, at) else { return Ok(false) };
    // The memory operand is the second one of the instruction.
    if pair.loaded_first && !commutative(pair.op) || std::env::var_os("FIRN_NO_LOADOP").is_some() {
        return Ok(false);
    }
    let (load, bin) = (&b.insts[at], &b.insts[at + 1]);
    match load.ty {
        FTy::F32 | FTy::F64 if matches!(pair.op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div) => {
            e.loc_at(load.loc);
            let mem = format!("{} {}", size_word(load.ty.bits()), ra.addr_mem(e, pair.addr));
            e.loc_at(bin.loc);
            emit_bin_mem(e, ra, pair.op, bin.ty, pair.other, pair.loaded, pair.d, Some(mem))?;
            Ok(true)
        }
        FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64 => Ok(fold_int_load(e, ra, load, bin, &pair)),
        _ => Ok(false),
    }
}

/// The integer form computes in place. With the other operand in a different register the copy
/// would cost what the fold saves, and it could overwrite a register of the address.
fn fold_int_load(e: &mut Emitter, ra: &Ra, load: &Inst, bin: &Inst, pair: &LoadOp) -> bool {
    let (Some(m), Loc::Reg(target)) = (mnemonic(pair.op), ra.a.loc(pair.d)) else { return false };
    if ra.a.imm(pair.other).is_some() || ra.a.place(pair.other) != Loc::Reg(target) {
        return false;
    }
    e.loc_at(load.loc);
    let mem = ra.addr_mem(e, pair.addr);
    e.loc_at(bin.loc);
    let bits = load.ty.bits();
    e.line(&format!("{} {}, {} {}", m, rn(target, bits), size_word(bits), mem));
    true
}

/// `*addr = *addr op src`, three adjacent instructions.
pub(super) struct Rmw {
    mnemonic: &'static str,
    src: String,
    bits: u32,
    addr: Val,
}

fn plain(ra: &Ra, v: Val) -> bool {
    ra.a.imm(v).is_none() && ra.a.cell(v).is_none() && !ra.a.alias.contains_key(&v) && !ra.f.is_secret(v)
}

/// An imm32 or a register; memory to memory does not exist.
fn rmw_source(ra: &Ra, v: Val, bits: u32) -> Option<String> {
    match ra.a.imm(v) {
        Some(k) => i32::try_from(k).ok().map(|k| k.to_string()),
        None if plain(ra, v) => match ra.a.place(v) {
            Loc::Reg(r) => Some(rn(r, bits)),
            Loc::Slot(_) => None,
        },
        None => None,
    }
}

pub(super) fn rmw_fold(ra: &Ra, b: &Block, at: usize) -> Option<Rmw> {
    let pair = load_and_reader(ra, b, at)?;
    let (load, store) = (&b.insts[at], b.insts.get(at + 2)?);
    let Op::Store { addr, val } = &store.op else { return None };
    let int_ty = matches!(load.ty, FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64);
    // `imul` has no form that writes memory.
    if !int_ty || pair.op == BinOp::Mul || store.ty != load.ty || *addr != pair.addr || *val != pair.d {
        return None;
    }
    // The memory is the first operand and the target.
    if !pair.loaded_first && !commutative(pair.op) {
        return None;
    }
    let once = ra.read.get(pair.d as usize).copied() == Some(1);
    let free = !ra.a.call_saves.contains_key(&(b.id as usize, at + 2));
    if !once || !free || ![pair.loaded, pair.d, pair.addr].iter().all(|v| plain(ra, *v)) {
        return None;
    }
    if std::env::var_os("FIRN_NO_RMW").is_some() {
        return None;
    }
    let bits = load.ty.bits();
    Some(Rmw { mnemonic: mnemonic(pair.op)?, src: rmw_source(ra, pair.other, bits)?, bits, addr: pair.addr })
}

pub(super) fn emit_rmw(e: &mut Emitter, ra: &Ra, fold: &Rmw) {
    let mem = ra.addr_mem(e, fold.addr);
    e.line(&format!("{} {} {}, {}", fold.mnemonic, size_word(fold.bits), mem, fold.src));
}
