// SPDX-License-Identifier: MPL-2.0
//! Entry points: support checks, variant selection and `emit_func_ra`.

use super::*;

/// Register aware emission of a function.
/// `None` = this path is not responsible, the base path takes over.
/// ROUND TK2 (r136): the frame this function will get -- the one of the
/// register path (after `compact_frame`) or of the base path.
pub(crate) fn frame_bytes(f: &Func) -> u64 {
    if !supported(f) {
        return crate::codegen_x86::base_frame_bytes(f);
    }
    allocate(f).frame.size
}

pub(crate) fn emit_func_ra(e: &mut Emitter, f: &Func) -> Option<Result<(), String>> {
    if !supported(f) {
        return None;
    }
    // TEMPO 15 (`addrsink.rs`): addresses `base + k` copied in front of each
    // access, so that each folds into its operand. Taken without asking --
    // see below for the comparison, which is only a measuring aid now.
    let choose = std::env::var_os("FIRN_ADDRSINK_CHOOSE").is_some();
    if !choose && !debug_vars_active(f) {
        if let Some(g) = crate::addrsink::sink(f) {
            if supported(&g) {
                if let Ok(alt) = emit_variant(&g) {
                    e.out.push_str(&alt);
                    return Some(Ok(()));
                }
            }
        }
    }
    let plain = match emit_variant(f) {
        Ok(t) => t,
        Err(err) => return Some(Err(err)),
    };
    // `FIRN_ADDRSINK_CHOOSE=1`: BOTH versions are emitted and the one with
    // fewer instructions wins, every instruction weighted by the loop depth
    // of its block (x 8 per level). Measured over `bin/firnc1.fi`: 174 of
    // 260 functions better sunk, and the other 86 lose 3,587 weighted
    // instructions against 27,121 won -- on the MP3 decoder and the bench
    // bank the choice changes not one executed instruction. It doubled the
    // code generation time (+0.8 s on `bin/firnc1.fi`), so sinking is taken
    // unconditionally and the comparison stays for measuring.
    if choose && !debug_vars_active(f) {
        if let Some(g) = crate::addrsink::sink(f) {
            if supported(&g) {
                if let Ok(alt) = emit_variant(&g) {
                    let depth = natural_loop_depth(f);
                    let (wp, wa) = (weighted_len(&plain, &f.name, &depth), weighted_len(&alt, &f.name, &depth));
                    if std::env::var_os("FIRN_ADDRSINK_DBG").is_some() {
                        eprintln!("ADDRSINK {} weighted original={} sunk={} -> {}", f.name, wp, wa,
                            if wa < wp { "sunk" } else { "original" });
                    }
                    if wa < wp {
                        e.out.push_str(&alt);
                        return Some(Ok(()));
                    }
                }
            }
        }
    }
    e.out.push_str(&plain);
    Some(Ok(()))
}

/// Instructions of an emitted function, each weighted 8^depth of the block
/// it stands in (block labels `.L<fn>__bb<N>:`; the cold arms after the
/// function count once).
pub(super) fn weighted_len(asm: &str, fname: &str, depth: &[u32]) -> u64 {
    let prefix = format!(".L{}__bb", crate::modules::asm_name(fname));
    let mut w: u64 = 1;
    let mut total: u64 = 0;
    for line in asm.lines() {
        let t = line.trim_start();
        if t.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            // a label
            w = 1;
            if let Some(rest) = t.strip_prefix(&prefix) {
                if let Some(num) = rest.strip_suffix(':') {
                    if let Ok(bi) = num.parse::<usize>() {
                        let d = depth.get(bi).copied().unwrap_or(0).min(6);
                        w = 8u64.pow(d);
                    }
                }
            }
            continue;
        }
        if t.starts_with('.') {
            continue; // .loc and other directives
        }
        total += w;
    }
    total
}

/// Allocation, the split of TEMPO 10, and the emission of ONE version of
/// the function -- the finished text.
pub(super) fn emit_variant(f: &Func) -> Result<String, String> {
    let a0 = &allocate(f);
    // ROUND TEMPO 10 -- CUTTING LIFETIMES UP AFTER YOU KNOW WHERE IT
    // PINCHES.
    //
    // The linear scan knows ONE interval and ONE slot per value. A
    // pointer that is set at the beginning and needed once more at the end
    // thus occupies its register over the whole function -- or none, and
    // then in the hot loop in between it is fetched from the frame at EVERY use. Measured over the MP3 decoder: "fetch from the frame"
    // was, with 10.0 of 137.7 million instructions, the biggest item that
    // still stood after TEMPO 9.
    //
    // `split::nach_zuteilung` puts a copy into the pre-header of the loop for exactly these values
    // and lets the body read the copy. The new,
    // short interval has the weight of the loop and mostly wins its register
    // -- a fetch per iteration becomes one per entry.
    //
    // ALLOCATION HAPPENS TWICE, and that is the point: a first version
    // cut in the optimiser, that is before anyone knows who gets a
    // register at all, and was measured TWO PERCENT WORSE (137.7 ->
    // 140.4). Where the new value gets only a slot, you pay for the
    // copy and gain nothing. So first allocate, then ask, then
    // cut -- and if in the second allocation not a single one of the new
    // values gets a register, the result is discarded.
    let mut own: Option<(Func, Alloc)> = None;
    if std::env::var_os("FIRN_NO_SPLIT").is_none() && !debug_vars_active(f) {
        let in_frame = |v: Val| matches!(a0.loc(v), Loc::Slot(_))
            && !a0.imms.contains_key(&v)
            && !a0.frame_addr.contains_key(&v)
            && !a0.fconst.contains_key(&v)
            && !a0.alias.contains_key(&v)
            && !a0.cells.contains_key(&v);
        if let Some((g, fresh)) = crate::split::after_allocation(f, &in_frame, crate::split::Limits::memory_operands()) {
            let a2 = allocate(&g);
            let gewonnen = fresh.iter().filter(|v| matches!(a2.loc(**v), Loc::Reg(_))).count();
            if std::env::var_os("FIRN_SPLIT_DBG").is_some() {
                eprintln!("SPLIT {} cut={} with register={}", f.name, fresh.len(), gewonnen);
            }
            if gewonnen > 0 {
                own = Some((g, a2));
            }
        }
    }
    let (f, a): (&Func, &Alloc) = match &own {
        Some((g, a2)) => (g, a2),
        None => (f, &a0),
    };
    // ROUND 82 (`FIRN_RA_STATS=1`): how good IS this allocation? One line per
    // function: how many values it has, how many of them got a register, how
    // many stayed on the stack, and how many `alloca` cells were promoted.
    // Everything else in this round measured throughput; this measures the
    // allocator itself, and `tools/bench82/ra_report.py` adds it up over a
    // whole library.
    if std::env::var_os("FIRN_RA_STATS").is_some() {
        let nv = f.val_types.len();
        let regs = a.locs.iter().filter(|l| matches!(l, Loc::Reg(_))).count();
        let imm = a.imms.len();
        let addr = a.frame_addr.len();
        // Values that neither sit in a register nor are an immediate nor a
        // frame address: those are the ones that really cost a memory access.
        let spilled = nv.saturating_sub(regs + imm + addr);
        eprintln!(
            "RA {} values={} regs={} imm={} frameaddr={} spilled={} cells={} insts={}",
            f.name, nv, regs, imm, addr, spilled, a.cells.len(), f.inst_count()
        );
        // ROUND 87: and WHY. One line more per function, same format.
        if let Some(t) = a.stats {
            eprintln!(
                "RA-WHY {} ivs={} crosscall={} crosscall_exact={} noiv={} secret={}                  lostcall={} lostplain={} evicted={} cellslost={} cellivs={} maxlive={}",
                f.name, t.ivs, t.cross_call, t.cross_call_exact, t.no_interval,
                t.secret, t.lost_call, t.lost_plain, t.evicted, t.cells_lost,
                t.cell_ivs, t.max_live
            );
        }
    }
    // The function is emitted into a buffer of its own first; after that the
    // register descriptor post pass strikes spill stores with an immediate
    // reload of the same value (445x statically in the tokenizer run, round 37).
    let mut tmp = Emitter::default();
    // ROUND TEMPO 2: only this path may write VEX (`--cpu=avx`). The
    // basic path stays with SSE -- there `simd.rs` holds `v128` values in the
    // registers, and a rewrite of `movss` to `vmovaps` would wipe out their
    // upper half.
    tmp.vex = crate::target::avx();
    if let Ok(nur) = std::env::var("FIRN_VEX_ONLY") {
        tmp.vex = tmp.vex && f.name.contains(&nur);
    }
    emit_with(&mut tmp, f, a)?;
    // ROUND 90: the panic arms of the checked operations, behind the
    // function they belong to. They go through the descriptor pass
    // with the rest -- every one of them starts with a `.L` label,
    // which resets the descriptor, so they can believe nothing.
    tmp.flush_cold();
    // ROUND TK2: the value slots are 8..=value_slots*8 (compact_frame)
    let text = expand_save_markers(&tmp.out, a);
    Ok(crate::flagreuse::run(&crate::superopt::run(&crate::phisink::strip_marks(&crate::fpomit::run(&crate::retsink::run(&crate::phisink::run(&crate::zextflow::run(&drop_redundant_zext(&descriptor_peephole(&text, a.value_slots))))))))))
}

/// Is VARIABLE information being produced (`--no-opt`, see `dwarf.rs`)?
/// Then the base path takes over: the debugger is told that every local sits
/// at a fixed frame offset, and that is true only while nothing lives in a
/// register.
///
/// ROUND 94: this used to ask for debug LINES, which now exist at every
/// build level (`fir::Loc`) -- asking that question would have sent every
/// optimized function down the base path and thrown the register allocation
/// away. Lines and variables are two different promises, and only the second
/// one needs the frame.
pub(super) fn debug_vars_active(_f: &Func) -> bool {
    crate::dwarf::with_variables()
}

pub(super) fn supported(f: &Func) -> bool {
    let basic = unsupported_basic(f);
    if let Some(g) = basic {
        if std::env::var_os("FIRN_RA_WARN").is_some()
            || std::env::var_os("FIRN_RA_STATS").is_some()
        {
            eprintln!("RA-BASE {} reason={} insts={}", f.name, g, f.inst_count());
        }
        return false;
    }
    true
}

/// Why does `f` fall back to the base path? `None` = allocation possible.
pub(super) fn unsupported_basic(f: &Func) -> Option<String> {
    // ROUND 52: `#[interrupt]` has a calling convention of its own (rescue all
    // registers, `iretq`). It sits on the base path of `codegen_x86.rs`.
    if f.interrupt {
        return Some("#[interrupt]".into());
    }
    if debug_vars_active(f) {
        return Some("variable debug information active".into());
    }
    // ROUND RFAST: `__sqrt` (fsqrt.rs) and `__bits` (fbits.rs) are emitted by
    // this path now (see `Op::Un` in `emit_inst`). Until then ONE of them
    // anywhere in a function sent the WHOLE function to the base path (every
    // value in a frame slot of its own). `math.floor`, `math.trunc`,
    // `math.fabs` and `math.sqrt` all contain one, so at `release-safe` and
    // `release-fast` -- the levels that inline -- every hot loop that calls
    // one of them lost its register allocation the moment the inliner pulled
    // the call in (docs/RELEASE-FAST-REGRESSION.md: the pixel loop of
    // `mc_raster` was 2.2 times slower than with the call left standing).
    // FLOATING POINT: this allocator knows only the integer registers. `f64`
    // lives in the SSE registers and needs a second register class with
    // intervals of its own. As long as that is missing, a function containing
    // `f64` goes over the base path in `codegen_x86.rs` — correct, but without
    // register allocation. Stated honestly in SPEC §14.1.f64.
    // ROUND 71: `f32` too. The linear scan knows only the integer registers;
    // as long as that is so, EVERY function with floating point in it goes
    // through the base path (SPEC 14.1.f64, restriction F1).
    // ROUND XMM3: floating point is at home on this path -- with a
    // sharply drawn boundary. What the output cannot do ITSELF here
    // still sends the whole function over the basic path:
    //
    //   * `bool` conversion from a floating-point number (the comparison with zero has
    //     its own rule for NaN, which is not here),
    //   * the CHECKED conversion (`CheckedCast`) with floating-point numbers,
    //   * `Select`, `Un`, `BinWrapSat` and system calls with floating-point numbers,
    //   * everything that touches `v128` (already excluded above).
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Cast { from, .. } => {
                    if i.ty == FTy::Bool && from.is_float() {
                        return Some("conversion float -> bool".into());
                    }
                }
                Op::CheckedCast { from, .. } => {
                    if from.is_float() || i.ty.is_float() {
                        return Some("checked conversion with float".into());
                    }
                }
                // ROUND XMM4: the sign reversal of a floating-point number can be done by
                // this path itself (flip a bit, `xorps`/`xorpd`). `!`
                // is not defined for floating-point numbers at all -- the
                // basic path catches that with its error message.
                Op::Un(op, x) => {
                    let fp = f.val_ty(*x).is_float() || i.ty.is_float();
                    // ROUND RFAST: `Sqrt` and `Bits` are emitted here too.
                    if fp && !matches!(op, UnOp::Neg | UnOp::Sqrt | UnOp::Bits) {
                        return Some("unary operation with float".into());
                    }
                }
                Op::Select { a, b: bv, .. } => {
                    if f.val_ty(*a).is_float() || f.val_ty(*bv).is_float() {
                        return Some("select with float".into());
                    }
                }
                Op::BinWrapSat { .. } => {
                    if i.ty.is_float() {
                        return Some("wrapping operation with float".into());
                    }
                }
                Op::Syscall { args } => {
                    if args.iter().any(|a| f.val_ty(*a).is_float()) {
                        return Some("system call with float".into());
                    }
                }
                _ => {}
            }
        }
    }
    // ROUND 82 sent every function with a `v128` to the basic path.
    //
    // ROUND TEMPO 4 lets a NARROW selection in: the instructions that the
    // sound decoder needs (`__v128_load`, `__v128_store`, `__v128_zero`,
    // `addps`/`subps`/`mulps`, `pshufd`). For them the output stands below in
    // this path, and then the rest of the function -- the whole
    // address calculation -- gets its register allocation too. Everything else (crypto,
    // byte shifting, the inputs and outputs of individual lanes) still goes
    // over the basic path with the cache from `simd.rs`.
    //
    // A `v128` as parameter or return value stays outside: that would be
    // work on the calling convention, and the decoder does not need it.
    if f.params.iter().any(|t| *t == FTy::V128) || f.ret == FTy::V128 {
        return Some("v128 as parameter or result".into());
    }
    if f.val_types.iter().any(|t| *t == FTy::V128) {
        for b in &f.blocks {
            for i in &b.insts {
                let v_dabei = i.ty == FTy::V128
                    || {
                        let mut buf = Vec::new();
                        i.op.uses(&mut buf);
                        buf.iter().any(|u| f.val_ty(*u) == FTy::V128)
                    };
                if !v_dabei {
                    continue;
                }
                match &i.op {
                    Op::Simd { kind, .. } => {
                        if !v128_ra_kind(*kind)
                            && !matches!(kind, crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 | crate::simd::SimdKind::GetU64)
                        {
                            return Some("vector instruction outside the narrow set".into());
                        }
                    }
                    Op::Copy { .. } => {}
                    // Loading and writing a whole vector -- comes from
                    // an `alloca` that was not promoted.
                    Op::Load { .. } | Op::Store { .. } => {}
                    _ => return Some("v128 in an instruction this path cannot emit".into()),
                }
            }
            if let Term::Ret(Some(v)) = &b.term {
                if f.val_ty(*v) == FTy::V128 {
                    return Some("v128 as result".into());
                }
            }
        }
    }
    if f.blocks.is_empty() {
        return Some("no blocks".into());
    }
    if let Some((i, b)) = f.blocks.iter().enumerate().find(|(i, b)| b.id as usize != *i) {
        return Some(format!("block numbers not consecutive (index {}, id {})", i, b.id));
    }
    for b in &f.blocks {
        if matches!(b.term, Term::Unset) {
            return Some(format!("block {} without terminator", b.id));
        }
        for i in &b.insts {
            match &i.op {
                Op::Call { .. }
                | Op::CallIndirect { .. }
                | Op::VtabAddr { .. }
                | Op::FnRef { .. }
                | Op::GlobalAddr { .. } => {}
                Op::Syscall { args } => {
                    if args.is_empty() || args.len() > 7 {
                        return Some(format!("syscall with {} arguments", args.len()));
                    }
                }
                // ROUND 52: inline assembler and MMIO go over the base
                // path. Both bind fixed registers and are `volatile`; the
                // allocation would have needed a special rule for that,
                // and a special rule in the allocator is exactly the sort
                // of code that produced the bug of round 40. Kernel code
                // therefore runs without register allocation — slower, but
                // provably right. Stated honestly in docs/ROUND52.md.
                Op::Asm { .. } => return Some("Inline-Assembler".into()),
                // ROUND 82: of the vector instructions exactly the three with
                // a SCALAR result get through here (`crc32`, `cpu_features`) —
                // they touch no xmm register and need no cache. Everything
                // that produces or consumes a `v128` goes over the base path;
                // `f.val_types` has already caught that above, but an
                // instruction whose result is scalar while an operand is a
                // vector would slip through, so it is named here too.
                Op::Simd { kind, .. } => {
                    if !matches!(
                        kind,
                        crate::simd::SimdKind::Crc32U8
                            | crate::simd::SimdKind::Crc32U64
                            | crate::simd::SimdKind::CpuFeatures
                            | crate::simd::SimdKind::GetU32
                            | crate::simd::SimdKind::GetU16
                            | crate::simd::SimdKind::GetU64
                    ) && !v128_ra_kind(*kind)
                    {
                        return Some("vector instruction".into());
                    }
                }
                Op::MmioLoad { .. } | Op::MmioStore { .. } => {
                    if !mmio_allocated() {
                        return Some("MMIO access".into());
                    }
                }
                _ => {}
            }
        }
    }
    None
}
