// SPDX-License-Identifier: MPL-2.0
//! Value analyses before allocation: promotable cells, immediates, direct frame addresses.

use super::*;

/// Finds `alloca`s that can live entirely in a register.
pub(crate) fn promotable_cells(f: &Func) -> HashMap<Val, FTy> {
    let mut cand: HashMap<Val, Option<FTy>> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Alloca { size, .. }) = (i.dst, &i.op) {
                if *size <= 8 && !f.is_secret(d) {
                    cand.insert(d, None);
                }
            }
        }
    }
    if cand.is_empty() {
        return HashMap::default();
    }
    let mut bad: Vec<Val> = Vec::new();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Load { addr } => {
                    if let Some(slot) = cand.get_mut(addr) {
                        match slot {
                            Some(t) if *t != i.ty => bad.push(*addr),
                            Some(_) => {}
                            None => *slot = Some(i.ty),
                        }
                    }
                    if let Some(d) = i.dst {
                        if f.is_secret(d) && cand.contains_key(addr) {
                            bad.push(*addr);
                        }
                    }
                }
                Op::Store { addr, val } => {
                    if let Some(slot) = cand.get_mut(addr) {
                        match slot {
                            Some(t) if *t != i.ty => bad.push(*addr),
                            Some(_) => {}
                            None => *slot = Some(i.ty),
                        }
                    }
                    if cand.contains_key(val) {
                        bad.push(*val); // the address escapes as a value
                    }
                }
                other => {
                    buf.clear();
                    other.uses(&mut buf);
                    for v in buf.iter() {
                        if cand.contains_key(v) {
                            bad.push(*v);
                        }
                    }
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                if cand.contains_key(v) {
                    bad.push(*v);
                }
            }
            _ => {}
        }
    }
    for b in bad {
        cand.remove(&b);
    }
    cand.into_iter().filter_map(|(v, t)| t.map(|t| (v, t))).collect()
}


// ------------------------------------ Immediate constants / direct addressing ---

/// Constants that may appear as an x86 immediate operand at EVERY use site.
/// They then need neither register nor slot, and their `const` instruction
/// disappears entirely.
pub(super) fn immediate_consts(f: &Func) -> HashMap<Val, i64> {
    // ROUND 92 -- A VALUE MAY BE WRITTEN MORE THAN ONCE DOWN HERE.
    //
    // Above the code generator FIR is SSA: one definition per value, so
    // "this value is defined by a `const`" and "this value IS that constant"
    // were the same sentence. `phi.rs` ends that. Eliminating a phi means
    // writing ONE value from several places -- one per incoming edge -- and
    // where the incoming value is computed in the predecessor itself the
    // computation writes the phi's value directly. A loop counter that
    // starts at 0 therefore has a `const.i32 0` writing it in the preheader
    // and an `add` writing it on the back edge.
    //
    // Measured, and that is what this note is for: without the count below
    // `tests/018_while_sum.fi` returned 0 instead of 55, because every read
    // of the sum was replaced by the immediate `0` of its FIRST definition
    // and the `add` on the back edge wrote a value nobody looked at again.
    // The same trap sits in `codegen_a64.rs::layout`.
    let mut defs: HashMap<Val, u32> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                *defs.entry(d).or_insert(0) += 1;
            }
        }
    }
    let mut cand: HashMap<Val, i64> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
                if defs.get(&d).copied().unwrap_or(0) != 1 {
                    continue;
                }
                // ROUND XMM3: a FLOATING-POINT NUMBER is never an immediate
                // operand. SSE knows no form with a constant, and putting its
                // bit pattern as a number into a `movss` operand
                // yields silent nonsense -- before this round the case
                // could not occur, because functions with floating point never
                // reached this path.
                if i.ty.is_float() {
                    continue;
                }
                let v = i.ty.truncate(*c);
                // Up to 32 bits the immediate may use the whole unsigned
                // range: `cmp $0xffffffff,%r9d` computes exactly right with
                // 32-bit operands. Without that, EOF (u32 0xFFFFFFFF) of all
                // things drops out of the immediates, and every EOF comparison
                // in the tokenizer loads its constant from a frame slot
                // (round 40: 52 such places in `tokenize` alone).
                let fits = if i.ty.bits() <= 32 {
                    v >= i32::MIN as i128 && v <= u32::MAX as i128
                } else {
                    v >= i32::MIN as i128 && v <= i32::MAX as i128
                };
                if !f.is_secret(d) && fits {
                    cand.insert(d, v as i64);
                }
            }
        }
    }
    if cand.is_empty() {
        return cand;
    }
    let mut bad: Vec<Val> = Vec::new();
    let kill = |v: Val, bad: &mut Vec<Val>| bad.push(v);
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                // Operand `a` goes through `load_ext` (movsx/movzx) -> no immediate.
                //
                // ROUND SPEED -- THE DIVISOR STAYS AN IMMEDIATE. It used to
                // be struck out here too, and that is what kept
                // `emit_div_const` from ever seeing a constant divisor:
                // `bench/firn/bytecount.fi` put its 251 in `r8` and divided
                // by the register, 16.7 million times. Nothing needs it
                // struck: the only place that reads the divisor is
                // `load_ext`, which turns an immediate into `mov rcx, 251`
                // exactly as it turns a register into `mov rcx, r8`.
                Op::Bin(BinOp::Div, a, _) | Op::Bin(BinOp::Rem, a, _) => {
                    kill(*a, &mut bad);
                }
                // `shl`/`shr` load their value with `load_ext` too (`shift.rs`), which takes an
                // immediate, so `1 << x` needs no register for the `1`.
                Op::Bin(BinOp::Rotr32, a, _) | Op::Bin(BinOp::Rotl, a, _) => kill(*a, &mut bad),
                Op::Cast { src, .. } => kill(*src, &mut bad),
                // untouchable (SPEC §9.2): unchanged as at the base path
                Op::Select { cond, a, b: b2 } => {
                    kill(*cond, &mut bad);
                    kill(*a, &mut bad);
                    kill(*b2, &mut bad);
                }
                Op::Barrier { val } => kill(*val, &mut bad),
                Op::SecureZero { addr, size } => {
                    kill(*addr, &mut bad);
                    kill(*size, &mut bad);
                }
                Op::MemCopy { dst, src, n, .. } => {
                    kill(*dst, &mut bad);
                    kill(*src, &mut bad);
                    kill(*n, &mut bad);
                }
                _ => {}
            }
        }
        match &b.term {
            Term::BrCond { cond, .. } => kill(*cond, &mut bad),
            Term::Switch { val, .. } => kill(*val, &mut bad),
            _ => {}
        }
    }
    for v in bad {
        cand.remove(&v);
    }
    cand
}

/// `alloca`s whose address appears only as a `load`/`store` address or as the
/// base of a `ptradd`: they are addressed through `rbp` directly, the pointer
/// never has to sit in a register.
pub(super) fn direct_frame_addrs(f: &Func, fr: &Frame) -> HashMap<Val, u64> {
    let mut cand: HashMap<Val, u64> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Alloca { .. }) = (i.dst, &i.op) {
                if let Some(Some(off)) = fr.alloca_off.get(d as usize).copied() {
                    if !f.is_secret(d) {
                        cand.insert(d, off);
                    }
                }
            }
        }
    }
    if cand.is_empty() {
        return cand;
    }
    let mut bad: Vec<Val> = Vec::new();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Load { .. } => {}
                Op::Store { val, .. } => bad.push(*val),
                Op::PtrAdd { off, .. } => bad.push(*off),
                other => {
                    buf.clear();
                    other.uses(&mut buf);
                    bad.extend(buf.iter().copied());
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                bad.push(*v)
            }
            _ => {}
        }
    }
    for v in bad {
        cand.remove(&v);
    }
    cand
}

// ------------------------------------------------------------- Linear scan ---
