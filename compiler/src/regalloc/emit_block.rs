// SPDX-License-Identifier: MPL-2.0
//! Per-block emission.

use super::*;

pub(super) fn emit_block(
    e: &mut Emitter,
    ra: &Ra,
    b: &Block,
    next: Option<BlockId>,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    // FUSION of `cmp` + conditional jump.
    //
    // Without it every comparison costs seven instructions: `cmp`, `setcc al`,
    // `movzx eax, al`, a copy into the target register, `test`, `jnz`, `jmp`.
    // So the bool value is produced, stored and checked against zero right
    // away. With the fusion there are three: `cmp`, `jcc`, `jmp`.
    //
    // Measured on `lib/html/mem.fi`: the inlined range check of `buf_at`
    // produces exactly this pattern, and the decoder runs through it up to
    // five times per character.
    //
    // Conditions (all needed):
    //   * the LAST instruction of the block is the comparison — only then can
    //     nothing change the flags between `cmp` and jump,
    //   * its result is the jump condition,
    //   * it is read EXACTLY ONCE (otherwise the bool value is needed),
    //   * no `secret` value (SPEC §9.2).
    // TEMPO 15: a comparison followed only by phi copies is moved behind
    // them, so that the fusion below applies (see `cmp_behind_copies`).
    if let Some(rb) = cmp_behind_copies(ra, b) {
        return emit_block(e, ra, &rb, next, site);
    }
    let mergeable = cmp_br_mergeable(ra, b);
    let n = if mergeable { b.insts.len() - 1 } else { b.insts.len() };
    let load_fold_at = cmp_load_fold(ra, b).map(|fold| fold.load_at);
    let mut folded_load = false;
    let mut rmw_skip = 0usize;
    for (ii, i) in b.insts[..n].iter().enumerate() {
        if load_fold_at == Some(ii) {
            continue;
        }
        if rmw_skip > 0 {
            rmw_skip -= 1;
            continue;
        }
        if ii + 2 < n {
            if let Some(fold) = rmw::rmw_fold(ra, b, ii) {
                e.loc_at(i.loc);
                rmw::emit_rmw(e, ra, &fold);
                rmw_skip = 2;
                continue;
            }
        }
        if folded_load {
            // the arithmetic instruction after a folded load: already emitted with the memory operand
            folded_load = false;
            continue;
        }
        if ii + 1 < n && fold_float_load(e, ra, b, ii)? {
            folded_load = true;
            continue;
        }
        // ROUND 94 -- the register allocated path carries the line table too.
        // Before this round it emitted only the `fn` line, which is why an
        // optimized build claimed the function's first line for its whole
        // body (measured: `inl.fi:7` for code out of `inl.fi:3`).
        e.loc_at(i.loc);
        // ROUND TEMPO 12: save caller-saved registers across a call.
        let saves = ra.a.call_saves.get(&(b.id as usize, ii));
        if let Some(l) = saves {
            // If directly before there stood a call that restored the same register from
            // the same slot, the value still stands there --
            // two calls in a row save only once.
            let prev_saves = if ii > 0 { ra.a.call_saves.get(&(b.id as usize, ii - 1)) } else { None };
            for (r, off, t) in l {
                if let Some(v) = prev_saves {
                    if v.iter().any(|(q, o, _)| q == r && o == off) {
                        continue;
                    }
                }
                e.line(&save_line(r, *off, *t, true));
            }
        }
        emit_inst(e, ra, i, site)?;
        if let Some(l) = saves {
            for (r, off, t) in l {
                e.line(&save_line(r, *off, *t, false));
            }
        }
    }
    if mergeable {
        if let Some(last) = b.insts.last() {
            e.loc_at(last.loc);
        }
        return emit_cmp_br(e, ra, b, next);
    }
    let f = ra.f;
    match &b.term {
        Term::Br(t) => {
            if next != Some(*t) {
                // ROUND TEMPO 11 -- THE JUMP TO THE COMPARISON BECOMES THE COMPARISON.
                //
                // A loop head that consists only of `cmp` + conditional jump
                // cost three instructions every iteration:
                //
                //     latch: ...
                //            jmp  head          <- taken every time
                //     head:  cmp  r11d, 8
                //            jge  exit
                //
                // If the head comparison stands directly in the way back instead of the `jmp`,
                // it is two (`cmp`, `jl body`) -- gcc calls that
                // loop rotation. Measured: 4.46 million unconditional
                // back jumps in the MP3 decoder, practically all of this kind.
                //
                // Why this cannot break anything: the head contains ONLY the
                // comparison, whose result is read exactly once (the
                // condition for the merge above). So it writes
                // nothing but the flags. Every value stands its whole
                // life in the same slot, so the copied comparison reads
                // the same operands at the same place as the original. The
                // handover registers (`fp_handover`) apply only within
                // ONE block -- the operands of the head come from
                // other blocks and therefore never lie there.
                //
                // Can be switched off with `FIRN_NO_ROTATE=1` (debugging).
                //
                // Second stage: before the comparison up to three
                // plain calculations may stand (`lea 0x8(r11),rdx; cmp r10,rdx`
                // in `rt.mem_copy`, `i += 1; cmp i,8` in the way back of
                // `synth`). The reasoning is the same and holds for every
                // instruction: the machine state at the end of `b` IS the one at the
                // entry of `t` (single edge, no copies behind it any more),
                // and the output of an instruction depends only on the fixed
                // slots of its values, not on where it stands. Admitted
                // is only what creates no jump labels of its own (no
                // checked calculations) and changes nothing but its target
                // (no writing, no call).
                if let Some(tb) = f.blocks.iter().find(|x| x.id == *t) {
                    let sunk = if std::env::var_os("FIRN_NO_ROTATE_SINK").is_none() {
                        cmp_behind_copies(ra, tb)
                    } else {
                        None
                    };
                    let tb = sunk.as_ref().unwrap_or(tb);
                    let costly = tb
                        .insts
                        .iter()
                        .filter(|i| !matches!(i.op, Op::GlobalAddr { .. } | Op::Const(_)))
                        .count();
                    let plain = costly <= 4
                        && tb.insts[..tb.insts.len().saturating_sub(1)].iter().all(|i| {
                            matches!(
                                i.op,
                                Op::GlobalAddr { .. }
                                    | Op::Bin(..)
                                    | Op::Un(..)
                                    | Op::Cast { .. }
                                    | Op::Copy { .. }
                                    | Op::Const(_)
                                    | Op::PtrAdd { .. }
                                    | Op::Load { .. }
                            )
                        });
                    if plain
                        && tb.id != b.id
                        && cmp_br_mergeable(ra, tb)
                        && std::env::var_os("FIRN_NO_ROTATE").is_none()
                        && !crate::pgo::instrument::enabled()
                    {
                        let load_fold_at = cmp_load_fold(ra, tb).map(|fold| fold.load_at);
                        for (ii, i) in tb.insts[..tb.insts.len() - 1].iter().enumerate() {
                            if load_fold_at == Some(ii) {
                                continue;
                            }
                            e.loc_at(i.loc);
                            emit_inst(e, ra, i, site)?;
                        }
                        e.loc_at(tb.insts[tb.insts.len() - 1].loc);
                        return emit_cmp_br(e, ra, tb, next);
                    }
                }
                e.line(&format!("jmp {}", block_label(&f.name, *t)));
            }
        }
        Term::Switch { val, ty, .. } => {
            // Round 51: the value travels DIRECTLY from its place to rax.
            // Formerly this path wrote it into its frame slot first, because
            // `emit_switch` could read it only from there — two memory
            // accesses per state change at the tokenizer (10,2 M Ir on
            // realweb).
            //
            // Guarantee to `ValueSource::Loaded`: `Ra::load_ext` ALWAYS emits
            // a write to `eax`/`rax` here. The only branch that would emit
            // nothing is "the source is the target register already" — and
            // `rax` is never handed out (see CALLEE_SAVED / TEMP_REGS /
            // ARG_SPARE / DIV_SPARE). For safety exactly that is checked
            // here.
            let (v, vty) = (*val, *ty);
            if matches!(ra.a.place(v), Loc::Reg("rax")) {
                return Err("internal error: switch value is in rax".to_string());
            }
            crate::codegen_switch::emit_switch(
                e,
                f,
                crate::codegen_switch::ValueSource::Loaded(&|e2: &mut Emitter, bits: u32| {
                    ra.load_ext(e2, "rax", v, vty, bits);
                }),
                &b.term,
            )?;
        }
        Term::BrCond { cond, then_bb, else_bb } => {
            if f.constant_time && f.is_secret(*cond) {
                return Err(format!(
                    "#[constant_time]: conditional jump in '{}' depends on a secret value (%{})",
                    f.name, cond
                ));
            }
            if f.val_ty(*cond) != FTy::Bool {
                return Err(format!(
                    "internal error: condition %{} in '{}' is {}, expected bool",
                    cond,
                    f.name,
                    f.val_ty(*cond).name()
                ));
            }
            let o = ra.opnd_w(*cond, 8);
            if o.contains('[') {
                e.line(&format!("cmp {}, 0", o));
            } else {
                e.line(&format!("test {}, {}", o, o));
            }
            if next == Some(*else_bb) {
                e.line(&format!("jnz {}", block_label(&f.name, *then_bb)));
            } else if next == Some(*then_bb) {
                e.line(&format!("jz {}", block_label(&f.name, *else_bb)));
            } else {
                e.line(&format!("jnz {}", block_label(&f.name, *then_bb)));
                e.line(&format!("jmp {}", block_label(&f.name, *else_bb)));
            }
        }
        Term::Ret(v) => {
            if let Some(v) = v {
                if f.ret.is_float() {
                    // ROUND XMM3: System V returns a floating-point result in xmm0.
                    ra.fp_into(e, "xmm0", *v, f.ret == FTy::F32);
                } else {
                ra.load_full(e, "rax", *v);
                }
            } else {
                // Round 51: NO `xor eax, eax` any more. A function with
                // return type `void` has no result value; System V
                // leaves `rax` undefined in that case, and in FIR
                // nobody reads the result of a void call (`Op::Call` without
                // `dst`). Measured at the tokenizer: 4.229.623 calls, so
                // just as many instructions for nothing.
            }
            epilogue(e, ra.a);
        }
        Term::Unset => {
            return Err(format!(
                "internal error: block bb{} in '{}' has no terminator",
                b.id, f.name
            ))
        }
    }
    Ok(())
}

/// **x86 load-op folding for floating point.** A `load.f64` whose ONLY reader is the arithmetic
/// instruction directly after it (`add/sub/mul/div`) becomes the memory operand of that
/// instruction:
///
/// ```text
///     movsd xmm14, qword ptr [r10+rdx*8]          mulsd xmm13, qword ptr [r10+rdx*8]
///     mulsd xmm13, xmm14                    ->
/// ```
///
/// One instruction and one register less. Only when the two instructions are ADJACENT: nothing
/// can write the memory or reuse an address register in between, so the value read is the same.
/// For `+` and `*` the load may be either operand (commutative, bit for bit); for `-` and `/`
/// only the second. Returns true when both instructions were emitted here.
/// `FIRN_NO_LOADOP=1` switches it off.
pub(super) fn fold_float_load(
    e: &mut Emitter,
    ra: &Ra,
    b: &Block,
    ii: usize,
) -> Result<bool, String> {
    let (i, nx) = (&b.insts[ii], &b.insts[ii + 1]);
    let addr = match &i.op {
        Op::Load { addr } if i.ty.is_float() => *addr,
        _ => return Ok(false),
    };
    let d = match i.dst {
        Some(d) => d,
        None => return Ok(false),
    };
    let (op, x, y) = match &nx.op {
        Op::Bin(op, x, y) if nx.ty == i.ty && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div) => {
            (*op, *x, *y)
        }
        _ => return Ok(false),
    };
    let nd = match nx.dst {
        Some(nd) => nd,
        None => return Ok(false),
    };
    if x == y || ra.read.get(d as usize).copied() != Some(1) || ra.a.cell(addr).is_some() || ra.a.alias.contains_key(&d) {
        return Ok(false);
    }
    if ra.a.call_saves.contains_key(&(b.id as usize, ii)) || ra.a.call_saves.contains_key(&(b.id as usize, ii + 1)) {
        return Ok(false);
    }
    if ra.a.alias.contains_key(&nd) || std::env::var_os("FIRN_NO_LOADOP").is_some() {
        return Ok(false);
    }
    let (a, bb) = if y == d {
        (x, y)
    } else if x == d && matches!(op, BinOp::Add | BinOp::Mul) {
        (y, x)
    } else {
        return Ok(false);
    };
    e.loc_at(i.loc);
    let mem = ra.addr_mem(e, addr);
    let single = i.ty == FTy::F32;
    let mem = format!("{} ptr {}", if single { "dword" } else { "qword" }, mem);
    e.loc_at(nx.loc);
    emit_bin_mem(e, ra, op, nx.ty, a, bb, nd, Some(mem))?;
    Ok(true)
}
