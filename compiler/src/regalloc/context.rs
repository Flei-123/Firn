// SPDX-License-Identifier: MPL-2.0
//! Emission context `Ra`: operand rendering and liveness queries during emission.

use super::*;

/// Register name at the wanted width.
pub(super) fn rn(name: &str, bits: u32) -> String {
    let b = match bits {
        8 => 0,
        16 => 1,
        32 => 2,
        _ => 3,
    };
    let tab: [[&str; 4]; 15] = [
        ["al", "ax", "eax", "rax"],
        ["cl", "cx", "ecx", "rcx"],
        ["dl", "dx", "edx", "rdx"],
        ["bl", "bx", "ebx", "rbx"],
        ["sil", "si", "esi", "rsi"],
        ["dil", "di", "edi", "rdi"],
        ["r8b", "r8w", "r8d", "r8"],
        ["r9b", "r9w", "r9d", "r9"],
        ["r10b", "r10w", "r10d", "r10"],
        ["r11b", "r11w", "r11d", "r11"],
        ["r12b", "r12w", "r12d", "r12"],
        ["r13b", "r13w", "r13d", "r13"],
        ["r14b", "r14w", "r14d", "r14"],
        ["r15b", "r15w", "r15d", "r15"],
        ["bpl", "bp", "ebp", "rbp"],
    ];
    let row = match name {
        "rax" => 0,
        "rcx" => 1,
        "rdx" => 2,
        "rbx" => 3,
        "rsi" => 4,
        "rdi" => 5,
        "r8" => 6,
        "r9" => 7,
        "r10" => 8,
        "r11" => 9,
        "r12" => 10,
        "r13" => 11,
        "r14" => 12,
        "r15" => 13,
        _ => 14,
    };
    tab[row][b].to_string()
}

pub(super) struct Ra<'a> {
    pub(super) f: &'a Func,
    pub(super) a: &'a Alloc,
    /// How often is every value read as an operand? Needed for fusing `cmp`
    /// and the conditional jump: only when the comparison result is read
    /// EXACTLY ONCE (namely by the terminator) may the `setcc` be left
    /// out.
    pub(super) read: Vec<u32>,
    pub(super) foreign_reads: Vec<u32>,
    /// Addresses whose only use is the memory access following IMMEDIATELY —
    /// they move entirely into its operand.
    pub(super) offset: HashMap<Val, Address>,
    /// Instructions (scaling `shl`/`mul`) that disappear entirely along the way.
    pub(super) skipped: crate::fx::HashSet<Val>,
    /// Instructions of which only the FILLING of their register is left:
    /// value -> source value. The rest of the computation sits in the memory
    /// operand of the following access.
    pub(super) preloader: HashMap<Val, Val>,
    /// ROUND TEMPO 3 -- sums in which the scaling of the index sits:
    /// value -> (base register, index register, factor). A single `lea`.
    pub(super) scale: HashMap<Val, (&'static str, &'static str, i64)>,
    /// ROUND TEMPO 2 -- the HANDOVER. Floating-point numbers that got no register
    /// but whose only reader stands shortly after in the same block:
    /// they go through `xmm2`/`xmm3` instead of through the frame. See
    /// `fp_handover`.
    pub(super) fp_hand: HashMap<Val, &'static str>,
}

/// Counts per value how often it appears as an operand (instructions, terminators).
pub(super) fn count_reads(f: &Func) -> Vec<u32> {
    let mut n = vec![0u32; f.val_types.len()];
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for v in buf.iter() {
                if let Some(c) = n.get_mut(*v as usize) {
                    *c += 1;
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                if let Some(c) = n.get_mut(*v as usize) {
                    *c += 1;
                }
            }
            _ => {}
        }
    }
    n
}

pub(super) fn count_foreign_reads(f: &Func) -> Vec<u32> {
    let mut n = vec![0u32; f.val_types.len()];
    let mut defined_in = vec![usize::MAX; f.val_types.len()];
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            let phi = matches!(i.op, Op::Phi { .. });
            for v in buf.iter() {
                if let Some(c) = n.get_mut(*v as usize).filter(|_| phi || defined_in[*v as usize] != bi) {
                    *c += 1;
                }
            }
            if let Some(slot) = i.dst.and_then(|d| defined_in.get_mut(d as usize)) {
                *slot = bi;
            }
        }
        if let Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } = &b.term {
            if let Some(c) = n.get_mut(*v as usize).filter(|_| defined_in[*v as usize] != bi) {
                *c += 1;
            }
        }
    }
    n
}

impl<'a> Ra<'a> {
    /// Operand of a value at full width.
    pub(super) fn opnd(&self, v: Val) -> String {
        if let Some(k) = self.a.imm(v) {
            return format!("{}", k);
        }
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => format!("qword ptr [rbp-{}]", off),
        }
    }
    /// Operand of a value at the width `bits`.
    pub(super) fn opnd_w(&self, v: Val, bits: u32) -> String {
        if let Some(k) = self.a.imm(v) {
            return format!("{}", k);
        }
        match self.a.place(v) {
            Loc::Reg(r) => rn(r, bits),
            Loc::Slot(off) => format!("{} [rbp-{}]", size_word(bits), off),
        }
    }
    /// ROUND XMM3 -- the operand of a floating-point value: either its
    /// `xmm` register or its slot. SSE instructions accept memory
    /// as second operand directly, so neither of the two
    /// cases needs a helper instruction.
    pub(super) fn fpo(&self, v: Val, single: bool) -> String {
        if let Some((label, _)) = self.a.fconst.get(&v) {
            return crate::fpool::operand(label, single);
        }
        if let Some(r) = self.fp_hand.get(&v) {
            return (*r).to_string();
        }
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => {
                format!("{} ptr [rbp-{}]", if single { "dword" } else { "qword" }, off)
            }
        }
    }
    // ---- ROUND TEMPO 4: the same three helpers for `v128` ---------------
    //
    // Difference to the floating-point number: sixteen octets wide, and the slot is
    // sixteen-fold aligned (`layout`), so `movaps` may read it.
    pub(super) fn vo(&self, v: Val) -> String {
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => format!("xmmword ptr [rbp-{}]", off),
        }
    }
    pub(super) fn v_work(&self, d: Val) -> &'static str {
        match self.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "xmm0",
        }
    }
    pub(super) fn v_into(&self, e: &mut Emitter, x: &str, v: Val) {
        let o = self.vo(v);
        if o == x {
            return;
        }
        e.line(&format!("movaps {}, {}", x, o));
    }
    pub(super) fn v_out(&self, e: &mut Emitter, d: Val, x: &str) {
        match self.a.loc(d) {
            Loc::Reg(r) => {
                if r != x {
                    e.line(&format!("movaps {}, {}", r, x));
                }
            }
            Loc::Slot(off) => e.line(&format!("movaps xmmword ptr [rbp-{}], {}", off, x)),
        }
    }
    /// Deliver the value in a register -- either it already lies in one,
    /// or it goes into the scratch register.
    pub(super) fn v_reg(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        let o = self.vo(v);
        if is_xmm_reg(&o) {
            return o;
        }
        e.line(&format!("movaps {}, {}", scratch, o));
        scratch.to_string()
    }
    /// Fetch the value into a specific `xmm` (for the scratch registers of the
    /// conversions and comparisons).
    pub(super) fn fp_into(&self, e: &mut Emitter, x: &str, v: Val, single: bool) {
        let o = self.fpo(v, single);
        if o == x {
            return;
        }
        if is_xmm(&o) {
            e.line(&format!("movaps {}, {}", x, o));
        } else {
            e.line(&format!("{} {}, {}", if single { "movss" } else { "movsd" }, x, o));
        }
    }
    /// Bring the result from an `xmm` to its slot -- if the value
    /// itself lives in a register, that is a copy, otherwise a write.
    pub(super) fn fp_out(&self, e: &mut Emitter, d: Val, x: &str, single: bool) {
        if let Some(r) = self.fp_hand.get(&d) {
            if x != *r {
                e.line(&format!("movaps {}, {}", r, x));
            }
            return;
        }
        match self.a.loc(d) {
            Loc::Reg(r) => {
                if r != x {
                    e.line(&format!("movaps {}, {}", r, x));
                }
            }
            Loc::Slot(off) => e.line(&format!(
                "{} {} ptr [rbp-{}], {}",
                if single { "movss" } else { "movsd" },
                if single { "dword" } else { "qword" },
                off,
                x
            )),
        }
    }
    /// The register IN which the calculation is done: the destination register, if it
    /// has one, otherwise the scratch register `xmm0`.
    pub(super) fn fp_work(&self, d: Val) -> &'static str {
        if let Some(r) = self.fp_hand.get(&d) {
            return *r;
        }
        match self.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "xmm0",
        }
    }

    /// ROUND XMM3 -- the memory location a pointer value points to.
    ///
    /// Two cases, and the second was the bug of this round: an
    /// `alloca` whose address stands fixed in the frame (`frame_addr`) has
    /// NO slot at all in which the address would stand -- it is inserted at every
    /// use as `[rbp-off]`. Whoever wants to fetch it into a register with `load_full`
    /// reads a slot that was never written and jumps into nothing.
    pub(super) fn addr_mem(&self, e: &mut Emitter, v: Val) -> String {
        // An address calculation that has moved entirely into the memory access
        // (`foldable_addresses`) stands in NO register and in no
        // slot -- it is only this text. Whoever loads it instead
        // reads a slot that was never written.
        if let Some(a) = self.offset.get(&v) {
            return a.text();
        }
        if let Some(off) = self.a.frame_addr.get(&v) {
            return format!("[rbp-{}]", off);
        }
        // ROUND TEMPO 6: if the address already lies in a register, it is
        // the memory operand. Until now it was ALWAYS copied to `rcx` first
        // -- a `mov` before every access, measured nine of them in `l3_dct3_9`
        // alone.
        if self.a.imm(v).is_none() && self.a.cell(v).is_none() && !self.a.alias.contains_key(&v) {
            if let Loc::Reg(r) = self.a.place(v) {
                return format!("[{}]", r);
            }
        }
        self.load_full(e, "rcx", v);
        "[rcx]".to_string()
    }

    /// Load a value completely into a scratch register.
    pub(super) fn load_full(&self, e: &mut Emitter, r: &str, v: Val) {
        let o = self.opnd(v);
        if o != r {
            e.line(&format!("mov {}, {}", r, o));
        }
    }
    /// Load a value sign/zero extended to `to_bits` into a scratch register.
    pub(super) fn load_ext(&self, e: &mut Emitter, r: &str, v: Val, ty: FTy, to_bits: u32) {
        if let Some(k) = self.a.imm(v) {
            // The immediate constant is already trimmed to the right type.
            e.line(&format!("mov {}, {}", rn(r, to_bits.max(32)), k));
            return;
        }
        let bits = ty.bits().max(8);
        if bits >= to_bits {
            let o = self.opnd_w(v, to_bits);
            let d = rn(r, to_bits);
            if o != d {
                e.line(&format!("mov {}, {}", d, o));
            }
            return;
        }
        let src = self.opnd_w(v, bits);
        match (ty.signed(), bits) {
            (true, _) if bits == 32 => {
                e.line(&format!("movsxd {}, {}", rn(r, to_bits), src))
            }
            (true, _) => e.line(&format!("movsx {}, {}", rn(r, to_bits), src)),
            (false, b) if b == 32 => e.line(&format!("mov {}, {}", rn(r, 32), src)),
            (false, _) => e.line(&format!("movzx {}, {}", rn(r, to_bits.min(32)), src)),
        }
    }
    /// Write a scratch register into the target value.
    pub(super) fn store_dst(&self, e: &mut Emitter, d: Val, r: &str) {
        match self.a.loc(d) {
            Loc::Reg(dr) => {
                if dr != r {
                    e.line(&format!("mov {}, {}", dr, r));
                }
            }
            Loc::Slot(off) => e.line(&format!("mov qword ptr [rbp-{}], {}", off, r)),
        }
    }
}

/// Does `v` live immediately AFTER instruction `ii` of block `bi`?
///
/// Backward walk from the block end: `live_out` is the start, every
/// write site deletes, every read site sets. Within ONE instruction
/// the read wins -- `v = v + 1` reads `v` before the write.
pub(super) fn live_after(f: &Func, live: &Live, v: Val, bi: usize, ii: usize) -> bool {
    let b = &f.blocks[bi];
    let mut alive = live.live_out[bi].get(v as usize).copied().unwrap_or(true);
    match &b.term {
        Term::BrCond { cond, .. } if *cond == v => alive = true,
        Term::Switch { val, .. } if *val == v => alive = true,
        Term::Ret(Some(x)) if *x == v => alive = true,
        _ => {}
    }
    let mut buf = Vec::new();
    for k in (ii + 1..b.insts.len()).rev() {
        let inst = &b.insts[k];
        if inst.dst == Some(v) {
            alive = false;
        }
        buf.clear();
        inst.op.uses(&mut buf);
        if buf.contains(&v) {
            alive = true;
        }
    }
    alive
}

/// Do `a` and `b` interfere (Chaitin)? Yes, as soon as at a write site of
/// the one the other still lives. The copy `exception` that writes `b` from `a`
/// does not count -- it is the reason for merging.
///
/// Only the WRITE SITES of the two values are checked; nothing else
/// can make them live at the same time. They stand ready in
/// `defsites`.
pub(super) fn interferes(
    f: &Func,
    live: &Live,
    defsites: &HashMap<Val, Vec<(usize, usize)>>,
    a: Val,
    b: Val,
    ausnahme: Option<(usize, usize)>,
) -> bool {
    // A parameter is written on entry, without an instruction. The other
    // would not be allowed to live there already -- which can only occur for a value
    // with several write sites at all. Simpler and
    // safe: a parameter is not merged.
    let np = f.params.len() as Val;
    if a < np && b < np {
        return true;
    }
    if a < np || b < np {
        let (pa, other) = if a < np { (a, b) } else { (b, a) };
        if defsites.contains_key(&pa) || live.live_in.first().map_or(true, |l| l.get(other as usize).copied().unwrap_or(true)) {
            return true;
        }
    }
    let copy_exempt = std::env::var_os("FIRN_NO_COALCOPY").is_none();
    for (x, y) in [(a, b), (b, a)] {
        for &(bi, ii) in defsites.get(&x).map(|v| v.as_slice()).unwrap_or(&[]) {
            if ausnahme == Some((bi, ii)) {
                continue;
            }
            if copy_exempt {
                if let Some(Op::Copy { src }) = f.blocks.get(bi).and_then(|b| b.insts.get(ii)).map(|i| &i.op) {
                    if *src == y {
                        continue;
                    }
                    let stable = defsites.get(src).map_or(true, |d| d.len() == 1);
                    let from_here = f.blocks[bi].insts[..ii]
                            .iter()
                            .filter(|k| k.dst == Some(y))
                            .all(|k| matches!(&k.op, Op::Copy { src: s2 } if s2 == src))
                        && f.blocks[bi].insts[..ii].iter().any(|k| k.dst == Some(y))
                        && !f.blocks[bi].insts[ii + 1..].iter().any(|k| k.dst == Some(y));
                    if stable && from_here {
                        continue;
                    }
                }
            }
            if live_after(f, live, y, bi, ii) {
                return true;
            }
        }
    }
    false
}
