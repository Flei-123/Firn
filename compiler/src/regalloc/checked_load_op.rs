// SPDX-License-Identifier: MPL-2.0
//! Load folding for checked arithmetic (`load_op.rs` does the unchecked forms).
//!
//! ```text
//!     mov edi, dword ptr [r12]          mov r8d, edx
//!     mov r8d, edx                 ->   imul r8d, dword ptr [r12]
//!     imul r8d, edi                     jo  .Lchksite
//!     jo  .Lchksite
//! ```
//!
//! The check and its panic stay exactly as they are. The failure arm reads the loaded operand a
//! second time: the branch is the next instruction, so nothing can have written the memory.
//! `FIRN_NO_CHECKED_LOADOP=1` switches it off.

use super::load_op::{commutative, mnemonic, paired, LoadOp};
use super::*;
use crate::panic_rt::{emit_checked_tail, overflow_condition, SiteCounter};

struct Fold {
    pair: LoadOp,
    ty: FTy,
    target: &'static str,
    mem: String,
}

/// Emits the load at `at` and the checked instruction behind it as one. Yields false (and emits
/// nothing but the address) when they stay two.
pub(super) fn fold_checked_load(e: &mut Emitter, ra: &Ra, b: &Block, at: usize, site: &mut SiteCounter) -> bool {
    let Some(pair) = checked_pair(ra, b, at) else { return false };
    let (load, bin) = (&b.insts[at], &b.insts[at + 1]);
    let Op::CheckedBin { msg, .. } = &bin.op else { return false };
    let Some(target) = target_register(ra, &pair, bin.ty) else { return false };
    e.loc_at(load.loc);
    let mem = ra.addr_mem(e, pair.addr);
    // The target is written before the memory is read.
    if mem.contains(target) {
        return false;
    }
    e.loc_at(bin.loc);
    emit(e, ra, &Fold { pair, ty: bin.ty, target, mem }, msg, site);
    true
}

fn checked_pair(ra: &Ra, b: &Block, at: usize) -> Option<LoadOp> {
    let pair = paired(ra, b, at, |op| match op {
        Op::CheckedBin { op, a, b, .. } => Some((*op, *a, *b)),
        _ => None,
    })?;
    let (load, bin) = (&b.insts[at], &b.insts[at + 1]);
    let word = matches!(load.ty, FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64) && bin.ty == load.ty;
    // Unsigned `*` is `mul` with rdx:rax, it has its own shapes in `checked_mul.rs`.
    let known = matches!(pair.op, BinOp::Add | BinOp::Sub) || pair.op == BinOp::Mul && bin.ty.signed();
    let swappable = !pair.loaded_first || commutative(pair.op);
    let off = std::env::var_os("FIRN_NO_CHECKED_LOADOP").is_some();
    (word && known && swappable && !off && !ra.f.is_secret(pair.d)).then_some(pair)
}

/// `add`/`sub` compute in the result register and recover the other operand from the result. A
/// product cannot be undone, so the other operand has to survive next to it.
fn target_register(ra: &Ra, pair: &LoadOp, ty: FTy) -> Option<&'static str> {
    let Loc::Reg(target) = ra.a.loc(pair.d) else { return None };
    let other_in_target = ra.a.place(pair.other) == Loc::Reg(target);
    let usable = ty.bits() >= 32 && !(pair.op == BinOp::Mul && other_in_target);
    usable.then_some(target)
}

fn emit(e: &mut Emitter, ra: &Ra, f: &Fold, msg: &str, site: &mut SiteCounter) {
    let bits = f.ty.bits();
    ra.load_ext(e, f.target, f.pair.other, f.ty, bits);
    let m = mnemonic(f.pair.op).unwrap_or("add");
    e.line(&format!("{} {}, {} {}", m, rn(f.target, bits), size_word(bits), f.mem));
    let condition = overflow_condition(f.ty);
    emit_checked_tail(e, f.pair.op, f.ty, condition, msg, site, &|e: &mut Emitter| restore(e, ra, f));
}

/// The failure arm prints the operands: the first one goes to rdx, the second one to rcx.
fn restore(e: &mut Emitter, ra: &Ra, f: &Fold) {
    load_memory(e, f.ty, &f.mem);
    if f.pair.op == BinOp::Mul {
        let (other_to, loaded_to) = if f.pair.loaded_first { ("rcx", "rdx") } else { ("rdx", "rcx") };
        ra.load_ext(e, other_to, f.pair.other, f.ty, 64);
        e.line(&format!("mov {}, rax", loaded_to));
        return;
    }
    let bits = f.ty.bits();
    let inverse = if f.pair.op == BinOp::Add { "sub" } else { "add" };
    e.line(&format!("mov rcx, {}", f.target));
    e.line(&format!("{} {}, {}", inverse, rn("rcx", bits), rn("rax", bits)));
    if bits == 32 && f.ty.signed() {
        e.line("movsxd rcx, ecx");
    }
    if f.pair.loaded_first {
        e.line("mov rdx, rax");
    } else {
        e.line("mov rdx, rcx");
        e.line("mov rcx, rax");
    }
}

/// The loaded operand, extended to 64 bits, into rax.
fn load_memory(e: &mut Emitter, ty: FTy, mem: &str) {
    match (ty.bits(), ty.signed()) {
        (32, true) => e.line(&format!("movsxd rax, dword ptr {}", mem)),
        (32, false) => e.line(&format!("mov eax, dword ptr {}", mem)),
        _ => e.line(&format!("mov rax, qword ptr {}", mem)),
    }
}
