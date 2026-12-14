// SPDX-License-Identifier: MPL-2.0
//! Folded addressing modes (`base + index*scale + disp`).

use super::*;

/// A memory operand that the processor computes itself:
/// `[base + index*factor + offset]` (x86-64 SIB addressing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    pub(super) base: &'static str,
    /// index register with factor 1, 2, 4 or 8
    pub(super) index: Option<(&'static str, i64)>,
    pub(super) offset: i64,
}

impl Address {
    pub(super) fn text(&self) -> String {
        let mut s = String::from("[");
        s.push_str(self.base);
        if let Some((r, f)) = self.index {
            s.push('+');
            s.push_str(r);
            if f != 1 {
                s.push('*');
                s.push_str(&f.to_string());
            }
        }
        if self.offset > 0 {
            s.push('+');
            s.push_str(&self.offset.to_string());
        } else if self.offset < 0 {
            s.push('-');
            s.push_str(&(-self.offset).to_string());
        }
        s.push(']');
        s
    }
}

thread_local! {
    static SYM_TEXT: std::cell::RefCell<crate::fx::HashMap<String, &'static str>> = std::cell::RefCell::new(crate::fx::HashMap::default());
}

/// Interned `'static` text for a symbolic address base (a handful of statics per program).
pub(super) fn intern_sym(s: String) -> &'static str {
    SYM_TEXT.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(t) = m.get(&s) {
            return *t;
        }
        let t: &'static str = Box::leak(s.clone().into_boxed_str());
        m.insert(s, t);
        t
    })
}

/// Address computations that may move completely into the memory access.
///
/// Up to round 43 this produced
///     lea r9, [r8+168]
///     mov r9, qword ptr [r9]
/// although x86-64 can do the offset itself:
///     mov r9, qword ptr [r8+168]
///
/// **Round 51** adds the other two parts of the x86 addressing — index
/// register and factor. Measured in the tokenizer (realweb, instruction
/// exact callgrind), before this round the picture was:
///
/// | pattern                                  |          Ir |  share |
/// |------------------------------------------|------------:|-------:|
/// | `shl k` + `lea (b,i,1)` + access         |  28.840.310 |  3,93 % |
/// | `lea (b,i,1)` + access                   |  16.231.553 |  2,21 % |
/// | `lea off(b)` + access                    |  14.432.184 |  1,97 % |
///
/// So what used to be
///     mov  r8, qword ptr [rbp-416]
///     shl  r8, 2
///     lea  r8, [r9+r8]
///     mov  r8d, dword ptr [r8]
/// now becomes
///     mov  r8, qword ptr [rbp-416]
///     mov  r8d, dword ptr [r9+r8*4]
///
/// **The conditions are deliberately tight**, because every loosening
/// extends the lifetime of the base — exactly the class that produced the
/// miscompile in round 40/41 (docs/ROUND41.md). Folding happens only when
///
///  * the address forming instruction is a `ptradd` or a **64-bit** `add`
///    (at 32 bits the addressing would NOT cut the overflow off),
///  * its result is read EXACTLY ONCE (terminators counted along),
///  * this one reader is the instruction following IMMEDIATELY in the
///    same block and is a `load`/`store` over exactly this address,
///  * base (and index, if any) lie in a register and are neither a frame
///    address nor a promoted cell nor a cell alias,
///  * for the factor: the scaling is a **64-bit** `shl` by 0..3 or a
///    `mul` by 1/2/4/8, sits IMMEDIATELY in front of the address forming
///    instruction, and its result is likewise read exactly once,
///  * no value of the chain is `secret` (SPEC §9.2: no data dependent
///    access).
///
/// The moment at which base and index are read thus shifts by exactly the
/// one or two instructions that **disappear entirely** in the process —
/// after that nothing lies between them any more, in particular no `call`.
/// The only registers written at the new place are the target of the access
/// (which reads its address first — `mov r8d, dword ptr [r9+r8*4]` is
/// correct) and the home of the skipped instructions, which is not written
/// at all any more.
///
/// Yields `(addresses per value, scalings skipped)`.
/// Can be switched off with FIRN_NO_FALTUNG=1 (troubleshooting).
pub(super) fn foldable_addresses(
    f: &Func,
    a: &Alloc,
    read: &[u32],
) -> (
    HashMap<Val, Address>,
    crate::fx::HashSet<Val>,
    HashMap<Val, Val>,
    HashMap<Val, (&'static str, &'static str, i64)>,
) {
    use crate::fx::HashSet;
    let mut out: HashMap<Val, Address> = HashMap::default();
    let mut away: HashSet<Val> = HashSet::default();
    let mut before: HashMap<Val, Val> = HashMap::default();
    // ROUND TEMPO 3 -- the SCALING INTO THE ADDRESS CALCULATION.
    //
    // A base pointer that SEVERAL accesses use cannot move into the
    // operand of a single instruction (that is what `out` is for). The
    // scaling of the index can, though: `lea d, [base + idx*4]` calculates
    // the same as `lea t, [idx*4]` followed by `lea d, [base + t]` -- in
    // one instruction instead of two. Measured in the hot loop of the
    // synthesis filter bank: there this pair stands twice per iteration.
    let mut scale: HashMap<Val, (&'static str, &'static str, i64)> = HashMap::default();
    if std::env::var_os("FIRN_NO_FALTUNG").is_some() {
        return (out, away, before, scale);
    }
    // ONE WRITER ONLY. Every map below is keyed by the VALUE, and the code
    // generator looks the value up at every instruction that writes it.
    // After phi elimination and coalescing a value can have several
    // writers -- the `q = q0` in front of a loop and the `q = q + 4` inside
    // it are the same value then. A fold decided for one writer was applied
    // to all of them: fUi's `canvas_fill_rect` got `lea r9, [r8+r9*4]` for
    // its `q = q + 4` (the start address `px + idx*4` of the other writer)
    // and wrote through a wild pointer -- x11demo at Xft.dpi 192 crashed
    // in release-fast after the merge of TEMPO 1-13 onto main.
    let mut defs: Vec<u32> = vec![0; f.val_types.len()];
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                if let Some(c) = defs.get_mut(d as usize) {
                    *c += 1;
                }
            }
        }
    }
    let single = |v: Val| defs.get(v as usize).copied() == Some(1);
    // Does the value simply lie in a register — without special handling?
    let pure_reg = |v: Val| -> Option<&'static str> {
        if a.imm(v).is_some() || a.cell(v).is_some() || f.is_secret(v) {
            return None;
        }
        if a.alias.contains_key(&v) || a.frame_addr.contains_key(&v) {
            return None;
        }
        match a.place(v) {
            Loc::Reg(r) => Some(r),
            Loc::Slot(_) => None,
        }
    };
    // GAPS-GLOBAL: a `globaladdr` with ONE reader (after `addrsink` gave every access its own
    // copy) needs no register: the access names the symbol itself. Without an index it is
    // `[rip + sym + k]` (every target); with an index it is `[sym + idx*F + k]` -- an absolute
    // 32-bit displacement, which only a non-PIC ELF target can link.
    let mut gname: HashMap<Val, &'static str> = HashMap::default();
    let mut gbase: HashMap<Val, Val> = HashMap::default();
    let gfold = std::env::var_os("FIRN_NO_GFOLD").is_none();
    let abs_ok = gfold && !crate::target::windows() && !crate::target::pic();
    if gfold {
        for b in &f.blocks {
            for (idx, i) in b.insts.iter().enumerate() {
                if let (Some(d), Op::GlobalAddr { name }) = (i.dst, &i.op) {
                    if single(d) && read.get(d as usize).copied() == Some(1) && !f.is_secret(d) {
                        let direct = match b.insts.get(idx + 1).map(|n| &n.op) {
                            Some(Op::Load { addr }) => *addr == d,
                            Some(Op::Store { addr, val }) => *addr == d && *val != d,
                            _ => false,
                        };
                        if abs_ok || direct {
                            gname.insert(d, intern_sym(crate::statics::label_of(name)));
                        }
                    }
                }
            }
        }
    }
    for b in &f.blocks {
        for (idx, i) in b.insts.iter().enumerate() {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            // (0) a global address read ONLY by the access right behind it
            if let (Some(sym), Op::GlobalAddr { .. }) = (gname.get(&d), &i.op) {
                if let Some(n) = b.insts.get(idx + 1) {
                    let fits = match &n.op {
                        Op::Load { addr } => *addr == d,
                        Op::Store { addr, val } => *addr == d && *val != d,
                        _ => false,
                    };
                    if fits {
                        out.insert(d, Address { base: intern_sym(format!("rip + {}", sym)), index: None, offset: 0 });
                    }
                }
                continue;
            }
            // (1) address forming instruction
            let (base, off) = match &i.op {
                Op::PtrAdd { base, off } => (*base, *off),
                // An `add` forms an address only when it computes at full
                // width. At 32 bits FIR cuts the result off, the addressing
                // would not do that.
                Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => (*x, *y),
                _ => continue,
            };
            if read.get(d as usize).copied() != Some(1) || f.is_secret(d) || !single(d) {
                continue;
            }
            if a.alias.contains_key(&d) || a.frame_addr.contains_key(&d) || a.cell(d).is_some() {
                continue;
            }
            // (2) the ONE reader is the access following immediately
            let n = match b.insts.get(idx + 1) {
                Some(n) => n,
                None => continue,
            };
            let fits = match &n.op {
                Op::Load { addr } => *addr == d,
                Op::Store { addr, val } => *addr == d && *val != d,
                _ => false,
            };
            if !fits {
                continue;
            }
            // Registers that the following access still has to READ itself —
            // they must not serve as a preload target.
            let value_reg: Option<&'static str> = match &n.op {
                Op::Store { val, .. } => match a.place(*val) {
                    Loc::Reg(r) => Some(r),
                    _ => None,
                },
                _ => None,
            };
            // The base either lies in a register already — or it is loaded
            // into the register of the address computation, which would
            // otherwise stay unused (case C, round 51):
            //     mov rax, qword ptr [rbp-8]      rather than   mov rax, [rbp-8]
            //     mov r9, qword ptr [rax+8]                     lea r9, [rax+8]
            //                                                   mov r9, [r9]
            let base_may_read = |v: Val| -> bool {
                !f.is_secret(v)
                    && a.cell(v).is_none()
                    && !a.alias.contains_key(&v)
                    && !a.frame_addr.contains_key(&v)
                    && a.imm(v).is_none()
            };
            // GAPS-FRAME: a frame address (`alloca`) plus index or constant straight into the
            // access: `[rbp + idx - N]` instead of `lea` + access.
            if gfold {
                if let Some(boff) = a.frame_addr.get(&base).copied() {
                    if let Some(k) = a.imm(off) {
                        let delta = k - boff as i64;
                        if (i32::MIN as i64..=i32::MAX as i64).contains(&delta) && !f.is_secret(off) {
                            out.insert(d, Address { base: "rbp", index: None, offset: delta });
                        }
                    } else if let Some(ir) = pure_reg(off) {
                        if ir != "rbp" {
                            out.insert(d, Address { base: "rbp", index: Some((ir, 1)), offset: -(boff as i64) });
                        }
                    }
                    continue;
                }
            }
            let gsym: Option<&'static str> = gname.get(&base).copied();
            let (br, base_preload) = if let Some(sym) = gsym {
                gbase.insert(d, base);
                (sym, false)
            } else {
                match pure_reg(base) {
                    Some(r) => (r, false),
                    None => match (a.loc(d), base_may_read(base)) {
                        (Loc::Reg(dr), true) if Some(dr) != value_reg => (dr, true),
                        _ => continue,
                    },
                }
            };
            // (3a) constant offset
            if let Some(k) = a.imm(off) {
                if (0..=i32::MAX as i64).contains(&k) && !f.is_secret(off) {
                    let bt = if gsym.is_some() { intern_sym(format!("rip + {}", br)) } else { br };
                    out.insert(d, Address { base: bt, index: None, offset: k });
                    if base_preload {
                        before.insert(d, base);
                    }
                }
                continue;
            }
            // A symbolic base with an index needs the absolute form.
            if gsym.is_some() && !abs_ok {
                continue;
            }
            // (3a2) ROUND GAPS-IDX -- `base + (y + c) * F`: the constant add (and the
            // scaling, if any) sit right in front of the address and have no other
            // reader. The sum folds into the displacement: `[base + y*F + c*F]`.
            // 64-bit wrap-around of the add and of the addressing are the same.
            if std::env::var_os("FIRN_NO_IDXDISP").is_none() && idx > 0 {
                let addc = |p: &Inst| -> Option<(Val, i64, Val)> {
                    let pd = p.dst?;
                    if p.ty.bits() != 64 {
                        return None;
                    }
                    let (y, k) = match &p.op {
                        Op::Bin(BinOp::Add, y, c) => (*y, a.imm(*c)?),
                        Op::Bin(BinOp::Sub, y, c) => (*y, a.imm(*c)?.checked_neg()?),
                        _ => return None,
                    };
                    if a.imm(y).is_some() {
                        return None;
                    }
                    if read.get(pd as usize).copied() != Some(1)
                        || !single(pd)
                        || f.is_secret(pd)
                        || a.alias.contains_key(&pd)
                        || a.frame_addr.contains_key(&pd)
                        || a.cell(pd).is_some()
                    {
                        return None;
                    }
                    Some((y, k, pd))
                };
                // a sunk `globaladdr` copy may stand between the chain and the address
                let mut j1 = idx - 1;
                while gsym.is_some() && j1 > 0 && b.insts[j1].dst.map_or(false, |x| gname.contains_key(&x)) {
                    j1 -= 1;
                }
                let p1 = &b.insts[j1];
                // scaled: add at j1-1, shl/mul at j1
                let mut hit: Option<(Val, i64, i64, Val, Option<Val>)> = None; // (y, k, factor, add dst, scale dst)
                if p1.dst == Some(off) && p1.ty.bits() == 64 && j1 > 0 && read.get(off as usize).copied() == Some(1) && single(off) && !f.is_secret(off) && !a.alias.contains_key(&off) && a.cell(off).is_none() {
                    let skal = match &p1.op {
                        Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                            Some(k) if (0..=3).contains(&k) => Some((*xi, 1i64 << k)),
                            _ => None,
                        },
                        Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                            Some(k) if [1, 2, 4, 8].contains(&k) => Some((*xi, k)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some((xi, fact)) = skal {
                        let p2 = &b.insts[j1 - 1];
                        if p2.dst == Some(xi) {
                            if let Some((y, k, pd)) = addc(p2) {
                                hit = Some((y, k, fact, pd, Some(off)));
                            }
                        }
                    }
                } else if let Some((y, k, pd)) = addc(p1) {
                    // unscaled: the add at idx-1 is the index itself
                    if pd == off {
                        hit = Some((y, k, 1, pd, None));
                    }
                }
                if let Some((y, k, fact, pd, sc)) = hit {
                    if let (Some(yr), Some(disp)) = (pure_reg(y), k.checked_mul(fact)) {
                        if (i32::MIN as i64..=i32::MAX as i64).contains(&disp) && (!base_preload || yr != br) && Some(yr) != None {
                            out.insert(d, Address { base: br, index: Some((yr, fact)), offset: disp });
                            away.insert(pd);
                            if let Some(s2) = sc {
                                away.insert(s2);
                            }
                            if base_preload {
                                before.insert(d, base);
                            }
                            continue;
                        }
                    }
                }
            }
            // (3b) index with factor: the scaling sits right in front of it
            if read.get(off as usize).copied() == Some(1) && idx > 0 && single(off) {
                let mut jb = idx - 1;
                while gsym.is_some() && jb > 0 && b.insts[jb].dst.map_or(false, |x| gname.contains_key(&x)) {
                    jb -= 1;
                }
                let p = &b.insts[jb];
                let skal = if p.dst == Some(off) && p.ty.bits() == 64 {
                    match &p.op {
                        Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                            Some(k) if (0..=3).contains(&k) => Some((*xi, 1i64 << k)),
                            _ => None,
                        },
                        Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                            Some(k) if [1, 2, 4, 8].contains(&k) => Some((*xi, k)),
                            _ => None,
                        },
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some((xi, fact)) = skal {
                    if !f.is_secret(off) && !a.alias.contains_key(&off) && a.cell(off).is_none() {
                        // Case A: the index lies in a register itself —
                        // the scaling disappears with no replacement.
                        if let Some(ir) = pure_reg(xi) {
                            if !base_preload || ir != br {
                                out.insert(
                                    d,
                                    Address { base: br, index: Some((ir, fact)), offset: 0 },
                                );
                                away.insert(off);
                                if base_preload {
                                    before.insert(d, base);
                                }
                                continue;
                            }
                        }
                        // Case B: the index lies in the frame, but the
                        // scaling has a register home. Then the UNSCALED
                        // value is loaded there and the factor is left to
                        // the addressing — one instruction instead of
                        // two.
                        if let (Loc::Reg(ir), true) = (a.loc(off), base_may_read(xi)) {
                            if ir != br && Some(ir) != value_reg {
                                out.insert(
                                    d,
                                    Address { base: br, index: Some((ir, fact)), offset: 0 },
                                );
                                before.insert(off, xi);
                                if base_preload {
                                    before.insert(d, base);
                                }
                                continue;
                            }
                        }
                    }
                }
            }
            // (3c) index directly from a register (factor 1)
            if let Some(ir) = pure_reg(off) {
                if !base_preload || ir != br {
                    out.insert(d, Address { base: br, index: Some((ir, 1)), offset: 0 });
                    if base_preload {
                        before.insert(d, base);
                    }
                }
            }
        }
    }
    // ---- TEMPO 15: base + constant with SEVERAL readers ---------------
    //
    // `l3_dct3_9` loads nine floats from `y`, `y+8`, ... and stores nine
    // results to the same places. After `cse` each address is ONE value
    // with two readers, so the rule above (exactly one reader, right behind)
    // left `lea r9, [r8+8]` + `movss xmm14, [r9]` for every one of them --
    // and a register per address for the whole function.
    //
    // An address `base + k` whose every reader is a memory access through
    // it can be written as `[base + k]` at each of them -- provided the
    // base's register still holds the base there, i.e. the base is LIVE at
    // every reader (the allocator never gives a live value's register to
    // anybody else, and `pure_reg` means one home for the whole life).
    // `FIRN_NO_MULTIFOLD=1` switches it off.
    if std::env::var_os("FIRN_NO_MULTIFOLD").is_none() {
        let mut live: Option<Live> = None;
        let nv = f.val_types.len();
        // the readers of every value, as (block, index); a terminator
        // reading it counts as (block, usize::MAX)
        let mut readers: Option<HashMap<Val, Vec<(usize, usize)>>> = None;
        for b in &f.blocks {
            for i in &b.insts {
                let d = match i.dst {
                    Some(d) if !out.contains_key(&d) && !away.contains(&d) => d,
                    _ => continue,
                };
                let (base, k) = match &i.op {
                    Op::PtrAdd { base, off } => match a.imm(*off) {
                        Some(k) => (*base, k),
                        None => continue,
                    },
                    Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => match (a.imm(*x), a.imm(*y)) {
                        (None, Some(k)) => (*x, k),
                        (Some(k), None) => (*y, k),
                        _ => continue,
                    },
                    _ => continue,
                };
                if !(i32::MIN as i64 + 1..=i32::MAX as i64).contains(&k) {
                    continue;
                }
                if read.get(d as usize).copied().unwrap_or(0) == 0 || f.is_secret(d) || !single(d) {
                    continue;
                }
                if a.alias.contains_key(&d) || a.frame_addr.contains_key(&d) || a.cell(d).is_some() {
                    continue;
                }
                let br = match pure_reg(base) {
                    Some(r) => r,
                    None => continue,
                };
                if base == d || f.is_secret(base) {
                    continue;
                }
                if readers.is_none() {
                    // the readers of the CANDIDATES only (every address with
                    // a constant offset) -- a list per value of the whole
                    // function cost measurable compile time
                    let mut want = vec![false; nv];
                    for bb in &f.blocks {
                        for ins in &bb.insts {
                            let is_cand = match &ins.op {
                                Op::PtrAdd { off, .. } => a.imm(*off).is_some(),
                                Op::Bin(BinOp::Add, x, y) if ins.ty.bits() == 64 => {
                                    a.imm(*x).is_some() != a.imm(*y).is_some()
                                }
                                _ => false,
                            };
                            if let (true, Some(dd)) = (is_cand, ins.dst) {
                                if let Some(w) = want.get_mut(dd as usize) {
                                    *w = true;
                                }
                            }
                        }
                    }
                    let mut rd: HashMap<Val, Vec<(usize, usize)>> = HashMap::default();
                    let mut buf = Vec::new();
                    for (bj, bb) in f.blocks.iter().enumerate() {
                        for (jj, ins) in bb.insts.iter().enumerate() {
                            buf.clear();
                            ins.op.uses(&mut buf);
                            buf.sort();
                            buf.dedup();
                            for u in &buf {
                                if want.get(*u as usize).copied().unwrap_or(false) {
                                    rd.entry(*u).or_default().push((bj, jj));
                                }
                            }
                        }
                        match &bb.term {
                            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                                if want.get(*v as usize).copied().unwrap_or(false) {
                                    rd.entry(*v).or_default().push((bj, usize::MAX));
                                }
                            }
                            _ => {}
                        }
                    }
                    readers = Some(rd);
                }
                let empty: Vec<(usize, usize)> = Vec::new();
                let rd = readers.as_ref().unwrap().get(&d).unwrap_or(&empty);
                if rd.is_empty() {
                    continue;
                }
                let all_mem = rd.iter().all(|&(bj, jj)| {
                    if jj == usize::MAX {
                        return false;
                    }
                    match &f.blocks[bj].insts[jj].op {
                        Op::Load { addr } => *addr == d,
                        Op::Store { addr, val } => *addr == d && *val != d,
                        Op::Simd { kind: crate::simd::SimdKind::Load, args, .. } => {
                            args.len() == 1 && args[0] == d
                        }
                        Op::Simd {
                            kind: crate::simd::SimdKind::Store | crate::simd::SimdKind::Store64,
                            args,
                            ..
                        } => args.len() == 2 && args[0] == d && args[1] != d,
                        _ => false,
                    }
                });
                if !all_mem {
                    continue;
                }
                if live.is_none() {
                    live = Some(compute_live(f));
                }
                let lv = live.as_ref().unwrap();
                let base_there = rd.iter().all(|&(bj, jj)| {
                    if jj == 0 {
                        lv.live_in[bj].get(base as usize).copied().unwrap_or(false)
                    } else {
                        live_after(f, lv, base, bj, jj - 1)
                    }
                });
                if !base_there {
                    continue;
                }
                out.insert(d, Address { base: br, index: None, offset: k });
            }
        }
    }
    // ---- second pass: pull the scaling into the sum --------------------
    //
    // Conditions, all necessary:
    //   * the sum is an address calculation of full width and has itself
    //     received NO folding (otherwise the instruction would already be gone),
    //   * the scaled part stands IMMEDIATELY before it and is read only here --
    //     then it may be dropped entirely without anything changing in the
    //     lifetimes,
    //   * base value and index lie in registers.
    if std::env::var_os("FIRN_NO_SKALA").is_none() {
        for b in &f.blocks {
            for (idx, i) in b.insts.iter().enumerate() {
                let d = match i.dst {
                    Some(d) => d,
                    None => continue,
                };
                if out.contains_key(&d) || away.contains(&d) || before.contains_key(&d) {
                    continue;
                }
                if !single(d) {
                    continue;
                }
                if f.is_secret(d) || a.alias.contains_key(&d) || a.cell(d).is_some() {
                    continue;
                }
                let (base, off) = match &i.op {
                    Op::PtrAdd { base, off } => (*base, *off),
                    Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => (*x, *y),
                    _ => continue,
                };
                if idx == 0 || read.get(off as usize).copied() != Some(1) || !single(off) {
                    continue;
                }
                if away.contains(&off) || out.contains_key(&off) || before.contains_key(&off) {
                    continue;
                }
                if f.is_secret(off) || a.alias.contains_key(&off) || a.cell(off).is_some() {
                    continue;
                }
                let gsc: Option<Val> = if abs_ok
                    && std::env::var_os("FIRN_NO_GSCALE").is_none()
                    && gname.contains_key(&base)
                    && !away.contains(&base)
                {
                    Some(base)
                } else {
                    None
                };
                let pidx = if gsc.is_some() && b.insts[idx - 1].dst == Some(base) && idx > 1 { idx - 2 } else { idx - 1 };
                let p = &b.insts[pidx];
                if p.dst != Some(off) || p.ty.bits() != 64 {
                    continue;
                }
                let skal = match &p.op {
                    Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                        Some(k) if (1..=3).contains(&k) => Some((*xi, 1i64 << k)),
                        _ => None,
                    },
                    Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                        Some(k) if [2, 4, 8].contains(&k) => Some((*xi, k)),
                        _ => None,
                    },
                    _ => None,
                };
                let (xi, fact) = match skal {
                    Some(v) => v,
                    None => continue,
                };
                let br = match gsc {
                    Some(g) => gname.get(&g).copied(),
                    None => pure_reg(base),
                };
                let (br, ir) = match (br, pure_reg(xi)) {
                    (Some(br), Some(ir)) => (br, ir),
                    _ => continue,
                };
                scale.insert(d, (br, ir, fact));
                away.insert(off);
                if let Some(g) = gsc {
                    away.insert(g);
                }
            }
        }
    }
    // The `globaladdr` behind a folded address is not emitted any more.
    for (d, g) in gbase.iter() {
        if out.contains_key(d) {
            away.insert(*g);
        }
    }
    (out, away, before, scale)
}
