// SPDX-License-Identifier: MPL-2.0
//! Function-level emission: prologue/epilogue, callee-saved saves, FP handover.

use super::*;

/// ROUND TEMPO 2 -- A HANDOVER REGISTER FOR FLOATING-POINT NUMBERS.
///
/// Twelve `xmm` are not enough in a densely calculated loop. Whoever gets none
/// lies in the frame, and then in the generated code there stood literally this:
///
/// ```text
///     movaps xmm0, xmm12
///     mulss  xmm0, xmm5
///     movss  [rbp-3912], xmm0     <- write it out
///     movss  xmm0, [rbp-3912]     <- and fetch it right back
///     addss  xmm0, [rbp-3936]
/// ```
///
/// Writing it out is unnecessary if the value has only ONE reader and that is
/// the immediately following instruction: then it can simply stay in the
/// register. `xmm3` is reserved for that (the allocator hands out only
/// `xmm4`-`xmm15`, `xmm0`/`xmm1` are the scratch registers of the calculation).
///
/// More than one handover can never be open at the same time -- a second
/// would get its reader only after the first, and then the reader of the first would no
/// longer be the immediately following instruction.
pub(super) fn fp_handover(
    f: &Func,
    a: &Alloc,
    read: &[u32],
) -> HashMap<Val, &'static str> {
    let mut out: HashMap<Val, &'static str> = HashMap::default();
    if std::env::var_os("FIRN_NO_FP_HAND").is_some() {
        return out;
    }
    // `xmm2` and `xmm3` the allocator NEVER hands out (`FP_POOL` begins at
    // `xmm4`), and the calculation does not use them as scratch registers (those are
    // `xmm0` and `xmm1`). In addition there are the registers of the pool that this
    // function does not need at all -- in a function with two hot
    // values those are ten.
    let mut hand: Vec<&'static str> = vec!["xmm2", "xmm3"];
    {
        let mut used: crate::fx::HashSet<&str> = crate::fx::HashSet::default();
        for l in a.locs.iter() {
            if let Loc::Reg(r) = l {
                if is_xmm(r) {
                    used.insert(r);
                }
            }
        }
        for r in a.cells.values() {
            if is_xmm(r) {
                used.insert(r);
            }
        }
        for r in FP_POOL.iter() {
            if !used.contains(r) {
                hand.push(r);
            }
        }
    }
    const WINDOW: usize = 16;
    let mut uses: Vec<Val> = Vec::new();
    for b in &f.blocks {
        // (start, end, value) per candidate, in order of generation.
        let mut cand: Vec<(usize, usize, Val)> = Vec::new();
        for (idx, i) in b.insts.iter().enumerate() {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            if !f.val_ty(d).is_float() || f.is_secret(d) {
                continue;
            }
            // Whoever already has a register needs no handover.
            if !matches!(a.loc(d), Loc::Slot(_)) {
                continue;
            }
            if a.cell(d).is_some() || a.alias.contains_key(&d) || a.imm(d).is_some() {
                continue;
            }
            if read.get(d as usize).copied() != Some(1) {
                continue;
            }
            // The producer must stand in the floating-point path of the output.
            let defines = match &i.op {
                Op::Bin(..) | Op::Copy { .. } | Op::Load { .. } | Op::Const(_) => true,
                Op::Un(UnOp::Neg, _) => true,
                Op::Cast { from, .. } => from.is_float() || i.ty.is_float(),
                _ => false,
            };
            if !defines {
                continue;
            }
            // Look for the ONE reader: in the same block, at most `FENSTER`
            // instructions further on, and no call in between (every `xmm` is
            // caller-saved).
            let mut readers: Option<usize> = None;
            for (j, n) in b.insts.iter().enumerate().skip(idx + 1).take(WINDOW) {
                if matches!(
                    &n.op,
                    Op::Call { .. }
                        | Op::CallIndirect { .. }
                        | Op::Syscall { .. }
                        | Op::ThreadSpawn { .. }
                        | Op::Asm { .. }
                ) {
                    break;
                }
                uses.clear();
                n.op.uses(&mut uses);
                if uses.contains(&d) {
                    let reads = match &n.op {
                        Op::Bin(..) | Op::Copy { .. } => n.ty.is_float(),
                        Op::Un(UnOp::Neg, _) => n.ty.is_float(),
                        Op::Cmp { ty, .. } => ty.is_float(),
                        Op::Cast { from, .. } => from.is_float(),
                        Op::Store { val, .. } => n.ty.is_float() && *val == d,
                        _ => false,
                    };
                    if reads {
                        readers = Some(j);
                    }
                    break;
                }
            }
            if let Some(j) = readers {
                cand.push((idx, j, d));
            }
        }
        // Two registers, greedy by start: a candidate gets one if
        // it is free until its reader. Overlaps otherwise really exist
        // -- `t1` is defined, then `t2`, and only afterwards are
        // both read.
        let mut busy_until: Vec<usize> = vec![0; hand.len()];
        for (s0, e0, d) in cand.into_iter() {
            let mut genommen = None;
            for k in 0..hand.len() {
                if busy_until[k] <= s0 {
                    busy_until[k] = e0;
                    genommen = Some(k);
                    break;
                }
            }
            if let Some(k) = genommen {
                out.insert(d, hand[k]);
            }
        }
    }
    out
}

pub(super) fn emit_with(e: &mut Emitter, f: &Func, a: &Alloc) -> Result<(), String> {
    let threaded = crate::blockorder::thread_empty_blocks(f, &|i| nocode::emits_no_code(a, i));
    let read = count_reads(f);
    let foreign_reads = count_foreign_reads(f);
    let (offset, skipped, preloader, scale) = foldable_addresses(f, a, &read);
    let fp_hand = fp_handover(f, a, &read);
    let f = threaded.as_ref().map_or(f, |t| &t.func);
    let ra = Ra { f, a, read, foreign_reads, offset, skipped, preloader, fp_hand, scale };
    // ROUND 72: one label counter per function (panic_rt.rs::SiteCounter).
    let mut site = crate::panic_rt::SiteCounter::new(&f.name);
    e.raw("");
    // Linker symbol through the one spot (codegen_x86::label -> modules::symbol)
    e.raw(&format!(".globl {}", label(&f.name)));
    e.raw(&format!("{}:", label(&f.name)));
    // Line of the `fn` declaration for the debugger (dwarf.rs).
    e.forget_loc();
    if let Some((file, line)) = crate::dwarf::fn_line(&f.name) {
        e.loc_at(crate::fir::Loc { file, line, col: 0, inl: 0 });
    }
    e.line("push rbp");
    e.line("mov rbp, rsp");
    if push_saves(a) {
        // w1call: the choice between `push` saves and slot saves is made after
        // the body exists (`expand_save_markers`).
        e.raw(MARK_PRO);
    } else {
        if a.frame.size > 0 {
            crate::codegen_x86::emit_frame(e, a.frame.size);
        }
        for (r, off) in &a.saved {
            e.line(&format!("mov qword ptr [rbp-{}], {}", off, r));
        }
    }
    // Bring the parameters out of the argument registers into their home.
    // CAUTION: `r8`/`r9` are argument registers 5/6 AND at the same time
    // possible homes of earlier parameters. That is why all slot targets come
    // first (they overwrite no register), then the register targets IN PARALLEL.
    // ROUND XMM3: System V counts the two classes SEPARATELY. A
    // floating-point parameter arrives in xmm0-xmm7 and uses NO
    // integer register -- before, this path stubbornly counted the position, which was
    // right as long as no function with floating point arrived here.
    let mut prolog_moves: Vec<(String, String)> = Vec::new();
    // The floating point homes are moved IN PARALLEL too: `xmm4`-`xmm7` are
    // argument registers AND homes. Emitted one by one, `movaps xmm7, xmm2`
    // (third parameter) destroyed the eighth parameter before its own
    // `movaps xmm12, xmm7` read it (paintb3 02_borders, painter.which_side).
    let mut fp_moves: Vec<(String, String)> = Vec::new();
    let mut int_i = 0usize;
    let mut sse_i = 0usize;
    let mut stack_i = 0usize;
    let mut from_stack: Vec<(usize, u64)> = Vec::new();
    let mut narrow_params: Vec<String> = Vec::new();
    for (i, t) in f.params.iter().enumerate() {
        if t.is_float() {
            if sse_i < crate::codegen_x86::SSE_REGS.len() {
                let r = crate::codegen_x86::SSE_REGS[sse_i];
                sse_i += 1;
                let single = *t == FTy::F32;
                match ra.a.loc(i as Val) {
                    Loc::Slot(off) => e.line(&format!(
                        "{} {} ptr [rbp-{}], {}",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        off,
                        r
                    )),
                    Loc::Reg(dst) => fp_moves.push((dst.to_string(), r.to_string())),
                }
                continue;
            }
        } else if int_i < ARG_REGS.len() {
            let r = ARG_REGS[int_i];
            int_i += 1;
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => e.line(&format!("mov qword ptr [rbp-{}], {}", off, r)),
                Loc::Reg(dst) => {
                    if *t == FTy::U32 {
                        narrow_params.push(dst.to_string());
                    }
                    prolog_moves.push((dst.to_string(), r.to_string()))
                }
            }
            continue;
        }
        // No register of its own class free any more: the value lies in the
        // frame of the CALLER, from [rbp+16], in the order of
        // the handover.
        from_stack.push((i, 16 + 8 * stack_i as u64));
        stack_i += 1;
    }
    parallel_reg_moves_narrow(e, &prolog_moves, &narrow_params);
    parallel_xmm_moves(e, &fp_moves);
    for (i, of) in from_stack {
        let t = f.params[i];
        if t.is_float() {
            let single = t == FTy::F32;
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => {
                    e.line(&format!(
                        "{} xmm0, {} ptr [rbp+{}]",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        of
                    ));
                    e.line(&format!(
                        "{} {} ptr [rbp-{}], xmm0",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        off
                    ));
                }
                Loc::Reg(dst) => e.line(&format!(
                    "{} {}, {} ptr [rbp+{}]",
                    if single { "movss" } else { "movsd" },
                    dst,
                    if single { "dword" } else { "qword" },
                    of
                )),
            }
        } else {
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => {
                    e.line(&format!("mov rax, qword ptr [rbp+{}]", of));
                    e.line(&format!("mov qword ptr [rbp-{}], rax", off));
                }
                Loc::Reg(dst) => e.line(&format!("mov {}, qword ptr [rbp+{}]", dst, of)),
            }
        }
    }
    // Parameters from the seventh on lie in the frame of the CALLER (System V:
    // [rbp+16], [rbp+24], … — in front of those sit the saved return address
    // and the saved rbp). They are fetched ONLY AFTER the parallel moves: their
    // target register could otherwise overwrite a source that is still needed.
    // `rax`, being a scratch register, is never the home of a value and may
    // serve as intermediate storage here.

    // Round 51: the blocks are no longer printed in their FIR order but
    // along traces (see `emit_order`).
    let mut order = crate::pgo::layout::emit_order(f)
        .or_else(|| crate::blockorder::order(f))
        .unwrap_or_else(|| emit_order(f));
    if let Some(t) = &threaded {
        order.retain(|&b| !t.dead[b]);
    }
    // ROUND SPEED -- a loop head starts at a 16 byte boundary.
    //
    // Round 3 moved blocks around, and two benchmarks whose emitted
    // instructions did not change by a single byte moved with them --
    // `sieve` and `bubblesort` got SLOWER although their hot loops got one
    // taken branch cheaper. What changed was the ADDRESS: a loop whose body
    // straddles a fetch window costs an extra window every iteration, and
    // where it straddles is decided by how much code stands in front of it.
    //
    // `rustc` writes `.p2align 4` in front of every hot loop for exactly
    // this reason. The third argument caps the padding: if reaching the
    // boundary would cost more than ten bytes, the alignment is skipped
    // rather than pushing ten nops into the instruction cache.
    let aligned = loop_entry_flags(f);
    for (k, &bi) in order.iter().enumerate() {
        let b = &f.blocks[bi];
        if aligned[bi] {
            e.raw("    .p2align 4, 0x90");
        }
        e.raw(&format!("{}:", block_label(&f.name, b.id)));
        if let Some(l) = crate::pgo::instrument::counter_line(&f.name, f.blocks.len(), bi) {
            e.line(&l);
        }
        // Fallthrough: if the jump target sits right behind it, the jump
        // disappears (saves one `jmp` per BrCond with else==next block).
        let next = order.get(k + 1).map(|&j| f.blocks[j].id);
        emit_block(e, &ra, b, next, &mut site)?;
    }
    Ok(())
}

/// w1call: callee-saved registers are saved with `push`/`pop` instead of
/// `sub rsp` + `mov [rbp-N]` when the finished function never touches its
/// frame otherwise (no `[rbp-` in the text; decided in `expand_save_markers`).
/// Measured on fib: -15 % wall time. `FIRN_NO_PUSH_SAVES=1` switches it off.
pub(super) const MARK_PRO: &str = "@@PUSH_SAVES_PROLOG@@";

pub(super) const MARK_EPI: &str = "@@PUSH_SAVES_EPILOG@@";

pub(super) fn push_saves(a: &Alloc) -> bool {
    !a.saved.is_empty()
        && a.call_saves.is_empty()
        && !crate::target::windows()
        && std::env::var_os("FIRN_NO_PUSH_SAVES").is_none()
}

/// Replace the two markers of `emit_with` by the lean (push/pop) or the
/// classic (slot) form, depending on whether the text uses the frame at all.
pub(super) fn expand_save_markers(text: &str, a: &Alloc) -> String {
    if !text.contains(MARK_PRO) {
        return text.to_string();
    }
    let body = text.replace(MARK_PRO, "").replace(MARK_EPI, "");
    let lean = !(body.contains("rbp-") || body.contains("rbp+r") || body.contains("rbp+-"));
    let n = a.saved.len() as u64;
    let extra = align_up(8 * n, 16) - 8 * n;
    let mut pro = String::new();
    let mut epi = String::new();
    if lean {
        for (r, _) in &a.saved {
            pro.push_str(&format!("    push {}\n", r));
        }
        if extra > 0 {
            pro.push_str(&format!("    sub rsp, {}\n", extra));
            epi.push_str(&format!("    lea rsp, [rbp-{}]\n", 8 * n));
        }
        for (r, _) in a.saved.iter().rev() {
            epi.push_str(&format!("    pop {}\n", r));
        }
        epi.push_str("    pop rbp\n    ret\n");
    } else {
        if a.frame.size > 0 {
            pro.push_str(&format!("    sub rsp, {}\n", a.frame.size));
        }
        for (r, off) in &a.saved {
            pro.push_str(&format!("    mov qword ptr [rbp-{}], {}\n", off, r));
            epi.push_str(&format!("    mov {}, qword ptr [rbp-{}]\n", r, off));
        }
        epi.push_str("    mov rsp, rbp\n    pop rbp\n    ret\n");
    }
    text.replace(&format!("{}\n", MARK_PRO), &pro).replace(&format!("{}\n", MARK_EPI), &epi)
}

pub(super) fn epilogue(e: &mut Emitter, a: &Alloc) {
    if push_saves(a) {
        e.raw(MARK_EPI);
        return;
    }
    for (r, off) in &a.saved {
        e.line(&format!("mov {}, qword ptr [rbp-{}]", r, off));
    }
    e.line("mov rsp, rbp");
    e.line("pop rbp");
    e.line("ret");
}

/// ROUND TEMPO 12: put a register into its slot (`hin`) or fetch it back
/// from there.
pub(super) fn save_line(r: &str, off: u64, t: FTy, hin: bool) -> String {
    let m = if is_xmm(r) {
        match t {
            FTy::F32 => format!("dword ptr [rbp-{}]", off),
            FTy::V128 => format!("xmmword ptr [rbp-{}]", off),
            FTy::V256 => format!("ymmword ptr [rbp-{}]", off),
            _ => format!("qword ptr [rbp-{}]", off),
        }
    } else {
        format!("qword ptr [rbp-{}]", off)
    };
    let op = if is_xmm(r) {
        match t {
            FTy::F32 => "movss",
            FTy::V128 => "movaps",
            FTy::V256 => "vmovdqu",
            _ => "movsd",
        }
    } else {
        "mov"
    };
    let whole = r.replacen('x', "y", 1);
    let r = if t == FTy::V256 { whole.as_str() } else { r };
    if hin {
        format!("{} {}, {}", op, m, r)
    } else {
        format!("{} {}, {}", op, r, m)
    }
}
