// SPDX-License-Identifier: MPL-2.0
//! The linear scan allocator itself (`allocate`).

use super::*;

pub fn allocate(f: &Func) -> Alloc {
    let nv = f.val_types.len();
    let nb = f.blocks.len();
    let mut locs: Vec<Loc> = Vec::with_capacity(nv);
    let (frame, _) = layout(f, 0);
    for v in 0..nv {
        locs.push(Loc::Slot(frame.slot.get(v).copied().unwrap_or(0)));
    }
    let mut alloc = Alloc {
        locs,
        alias: HashMap::default(),
        alias_src: HashMap::default(),
        imms: HashMap::default(),
        frame_addr: HashMap::default(),
        fconst: HashMap::default(),
        cells: HashMap::default(),
        cell_ty: HashMap::default(),
        saved: Vec::new(),
        call_saves: HashMap::default(),
        frame,
        stats: None,
        value_slots: nv,
    };
    // Safety net against an explosion of memory/time on huge functions:
    // then it stays with the (correct) stack model.
    if nb == 0 || nv == 0 || nv.saturating_mul(nb) > 8_000_000 {
        return alloc;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return alloc;
    }

    let live = compute_live(f);
    // ROUND 87: the cause distribution, only when it is asked for.
    let mut st = RaStats::default();
    let want_stats = std::env::var_os("FIRN_RA_STATS").is_some();
    // ROUND 87, STAGE 2 -- the exact crossings are no longer just a
    // measurement, they are the answer the allocator works with.
    //
    // Only when the data flow reached its fixed point: below the round limit
    // of `compute_live` the live sets may be TOO SMALL, and a value that is
    // wrongly thought not to survive a call would get `r10` and be destroyed
    // by that call. Then the conservative interval question stands again,
    // exactly as before this round. `FIRN_RA_ROUGH=1` forces that state for
    // troubleshooting.
    let mut exact = if live.converged && std::env::var_os("FIRN_RA_ROUGH").is_none() {
        Some(exact_crossings(f, &live))
    } else {
        None
    };
    let depth = loop_depth(f);
    let cells = promotable_cells(f);

    // ROUND TEMPO 6 -- FLOATING-POINT CONSTANTS INTO THE POOL.
    //
    // They then need neither a register nor a slot: every use reads them
    // as a memory operand from `.rodata`. Condition: the value is touched ONLY
    // in the floating-point path of the output (otherwise someone would fetch it with `mov`
    // from a slot that does not exist) and is not `secret`.
    let mut fconst: HashMap<Val, (String, bool)> = HashMap::default();
    let only_here = match std::env::var("FIRN_FPOOL_ONLY") {
        Ok(v) => f.name.contains(&v),
        Err(_) => true,
    };
    if std::env::var_os("FIRN_NO_FPOOL").is_none() && only_here {
        let fp_ok_pre = fp_taugt(f);
        // ROUND 92 APPLIES HERE TOO: after the resolution of the `phi` nodes
        // a value may be written SEVERAL TIMES -- a loop variable that
        // starts at `1.0` has the `const` in the pre-header and a copy on the
        // back edge, both to the SAME value. Whoever puts such a value into the
        // pool reads the 1.0 forever in the loop -- measured:
        // `math.powi(2.0, 10)` gave 1.0 instead of 1024.0. So only values with EXACTLY
        // ONE write site (the same rule as in `immediate_consts`).
        let mut defs: HashMap<Val, u32> = HashMap::default();
        for b in &f.blocks {
            for i in &b.insts {
                if let Some(d) = i.dst {
                    *defs.entry(d).or_insert(0) += 1;
                }
            }
        }
        for b in &f.blocks {
            for i in &b.insts {
                if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
                    if !i.ty.is_float() || f.is_secret(d) {
                        continue;
                    }
                    if defs.get(&d).copied().unwrap_or(0) != 1 {
                        continue;
                    }
                    if (d as usize) >= nv || !fp_ok_pre[d as usize] {
                        continue;
                    }
                    let single = i.ty == FTy::F32;
                    let bits = i.ty.truncate(*c) as u64
                        & if single { 0xffff_ffff } else { u64::MAX };
                    let label = crate::fpool::intern(bits, single);
                    fconst.insert(d, (label, single));
                }
            }
        }
    }

    // ROUND TEMPO 2 -- FLOATING-POINT CELLS INTO AN `xmm`.
    //
    // A cell is an `alloca` that holds a variable (loop sum,
    // counter). Until now it could only get an INTEGER register: an
    // `f32` sum then travelled with every access via `movd` between `r13` and
    // the arithmetic unit -- or, if no register was free, stayed entirely in its
    // slot. Measured in the sound decoder: `synth` holds eight
    // sums and therefore went into the frame and back sixteen times per iteration.
    //
    // A cell may go into the SSE class if it holds a floating-point number AND
    // every value that is loaded from it is read only in the floating-point path of the output
    // (`fp_taugt` -- the same condition that fixed the bug from
    // round XMM 3: the calling convention copies aggregates
    // eight bytes at a time and reads an `f64` with `mov` in doing so).
    let fp_ok = fp_taugt(f);
    let mut fp_cells: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    if std::env::var_os("FIRN_NO_FP_CELLS").is_none() {
        for (&c, t) in cells.iter() {
            if !t.is_float() {
                continue;
            }
            let mut gut = true;
            for b in &f.blocks {
                for i in &b.insts {
                    if let (Op::Load { addr }, Some(d)) = (&i.op, i.dst) {
                        if *addr == c && ((d as usize) >= nv || !fp_ok[d as usize]) {
                            gut = false;
                        }
                    }
                }
            }
            if gut {
                fp_cells.insert(c);
            }
            if std::env::var_os("FIRN_FPCELL_DEBUG").is_some() {
                eprintln!("FPCELL {} cell={} type={} suitable={}", f.name, c, t.name(), gut);
            }
        }
    }
    alloc.imms = immediate_consts(f);
    alloc.frame_addr = direct_frame_addrs(f, &alloc.frame);
    for v in alloc.imms.keys() {
        alloc.locs[*v as usize] = Loc::Slot(0);
    }

    // Where does something get destroyed, and what (round 90). ONE list, from
    // ONE table -- see `inst_clobbers`. The rough answer below sums the masks
    // over the interval, the exact one over the control flow; before round 90
    // these were two lists with two different op sets, and the difference was
    // the bug of this round.
    let mut clob_pos: Vec<(usize, RegMask)> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let m = inst_clobbers(i);
            if m != 0 {
                clob_pos.push((live.pos[bi][ii], m));
            }
        }
    }
    // The interval answer: everything destroyed anywhere between the first
    // and the last touch of the value. Always safe, never finer than the
    // control flow.
    let rough = |sp: usize, ep: usize| -> RegMask {
        let mut m: RegMask = 0;
        for &(p, k) in clob_pos.iter() {
            if sp <= p && p <= ep {
                m |= k;
            }
        }
        m
    };

    // ROUND TEMPO 12 -- WHAT A CALL REALLY COSTS.
    //
    // Until now "crosses a call" meant: only the five callee-saved
    // registers, for floating-point numbers NO register AT ALL. In `l3_huffman` 92 values cross
    // the one, rarely taken call `l3_pow_43` -- and therefore lay
    // in the frame, also in the hot loop that never executes it.
    //
    // The alternative is what every translator does: the value gets an
    // arbitrary register, and only AT THE CALL is it stored and
    // restored. That costs two instructions per call and pays off when the
    // value is used more often than the calls that it crosses run.
    // Only real calls (`call`, `call rax`); `syscall`, threads and `cpuid`
    // stay hard boundaries. `FIRN_NO_CALLSAVE=1` switches it off.
    let callsave_on = std::env::var_os("FIRN_NO_CALLSAVE").is_none()
        && match std::env::var("FIRN_CS_FN") {
            Ok(x) => f.name.contains(&x),
            Err(_) => true,
        };
    let mut calls: Vec<(usize, u64, usize, usize)> = Vec::new(); // (pos, gewicht, block, index)
    let mut clob_nc: Vec<(usize, RegMask)> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let m = inst_clobbers(i);
            if matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. }) {
                calls.push((live.pos[bi][ii], 10u64.saturating_pow(depth[bi]), bi, ii));
            } else if m != 0 {
                clob_nc.push((live.pos[bi][ii], m));
            }
        }
    }
    let rough_nc = |sp: usize, ep: usize| -> RegMask {
        let mut m: RegMask = 0;
        for &(p, k) in clob_nc.iter() {
            if sp <= p && p <= ep {
                m |= k;
            }
        }
        m
    };
    // Cost of the calls that really lie INSIDE (s < p < e): store +
    // restore per run. A call AT the edge is the last reader or
    // the producer and needs nothing.
    let call_cost = |sp: usize, ep: usize| -> u64 {
        let mut c: u64 = 0;
        for &(p, w, _, _) in calls.iter() {
            if sp < p && p < ep {
                c = c.saturating_add(w.saturating_mul(2));
            }
        }
        c
    };
    let mut save_set: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    let cs_int = std::env::var_os("FIRN_CS_INT").is_some();
    let cs_k: u64 = std::env::var("FIRN_CS_K").ok().and_then(|v| v.parse().ok()).unwrap_or(2);

    // intervals + weights
    let mut start = vec![usize::MAX; nv];
    let mut end = vec![0usize; nv];
    let mut weight = vec![0u64; nv];
    let touch = |v: Val, p: usize, w: u64, start: &mut Vec<usize>, end: &mut Vec<usize>, weight: &mut Vec<u64>| {
        let v = v as usize;
        if v >= nv {
            return;
        }
        if p < start[v] {
            start[v] = p;
        }
        if p > end[v] {
            end[v] = p;
        }
        weight[v] = weight[v].saturating_add(w);
    };
    for i in 0..f.params.len() {
        touch(i as Val, 0, 1, &mut start, &mut end, &mut weight);
    }
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        let w = 10u64.saturating_pow(depth[bi]);
        for v in 0..nv {
            if live.live_in[bi][v] {
                touch(v as Val, live.block_start[bi], 0, &mut start, &mut end, &mut weight);
            }
            if live.live_out[bi][v] {
                touch(v as Val, live.block_end[bi], 0, &mut start, &mut end, &mut weight);
            }
        }
        for (ii, i) in b.insts.iter().enumerate() {
            let p = live.pos[bi][ii];
            buf.clear();
            i.op.uses(&mut buf);
            let uses: Vec<Val> = buf.clone();
            for u in uses {
                touch(u, p, w, &mut start, &mut end, &mut weight);
            }
            if let Some(d) = i.dst {
                touch(d, p, w, &mut start, &mut end, &mut weight);
            }
        }
        let tv = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            touch(v, live.block_end[bi], w, &mut start, &mut end, &mut weight);
        }
    }

    // ---- ROUND TEMPO 13: LIFETIME WITH GAPS ------------------------------
    //
    // Until now an interval was `[first touch, last touch]`
    // in one piece. A value that is needed at the beginning of the function and
    // once more at the end occupied its register continuously in between -- also
    // through every loop in which it does not occur at all. `l3_huffman`: 86
    // "simultaneously live" values with 14 registers.
    //
    // Now every value gets one PIECE per block: from the block start, if it lives
    // in (otherwise from the first touch), to the block end, if it lives
    // out (otherwise to the last touch). Two values interfere
    // exactly when two of their pieces overlap. That is the
    // liveness from the data-flow analysis, hence correct for every control-flow
    // shape -- the block order no longer matters.
    //
    // Only with a fixed point of the liveness (otherwise the sets could
    // be too small, the same caution as with `exact_crossings`). `FIRN_NO_HOLES=1`
    // restores the old scan.
    let holes = live.converged && std::env::var_os("FIRN_NO_HOLES").is_none();
    let mut segs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nv];
    if holes {
        let mut first = vec![usize::MAX; nv];
        let mut last = vec![0usize; nv];
        let mut seen: Vec<usize> = Vec::new();
        let mut ubuf: Vec<Val> = Vec::new();
        for (bi, b) in f.blocks.iter().enumerate() {
            seen.clear();
            {
                let mark = |v: Val, p: usize, first: &mut Vec<usize>, last: &mut Vec<usize>, seen: &mut Vec<usize>| {
                    let v = v as usize;
                    if v >= nv {
                        return;
                    }
                    if first[v] == usize::MAX {
                        first[v] = p;
                        last[v] = p;
                        seen.push(v);
                    } else {
                        if p < first[v] {
                            first[v] = p;
                        }
                        if p > last[v] {
                            last[v] = p;
                        }
                    }
                };
                if bi == 0 {
                    for k in 0..f.params.len() {
                        mark(k as Val, 0, &mut first, &mut last, &mut seen);
                    }
                }
                for (ii, i) in b.insts.iter().enumerate() {
                    let p = live.pos[bi][ii];
                    ubuf.clear();
                    i.op.uses(&mut ubuf);
                    for &u in ubuf.iter() {
                        mark(u, p, &mut first, &mut last, &mut seen);
                    }
                    if let Some(d) = i.dst {
                        mark(d, p, &mut first, &mut last, &mut seen);
                    }
                }
                let tv = match &b.term {
                    Term::BrCond { cond, .. } => Some(*cond),
                    Term::Switch { val, .. } => Some(*val),
                    Term::Ret(Some(v)) => Some(*v),
                    _ => None,
                };
                if let Some(v) = tv {
                    mark(v, live.block_end[bi], &mut first, &mut last, &mut seen);
                }
            }
            for v in 0..nv {
                let li = live.live_in[bi][v];
                let lo = live.live_out[bi][v];
                let t = first[v] != usize::MAX;
                if !li && !lo && !t {
                    continue;
                }
                let a = if li { live.block_start[bi] } else if t { first[v] } else { live.block_start[bi] };
                let z = if lo { live.block_end[bi] } else if t { last[v] } else { a };
                let a = if bi == 0 && t && first[v] < a { first[v] } else { a };
                segs[v].push((a.min(z), z.max(a)));
            }
            for &v in seen.iter() {
                first[v] = usize::MAX;
                last[v] = 0;
            }
        }
    }

    // ---- ROUND TEMPO 8: MERGING COPIES (copy coalescing) ----------------
    //
    // WHY. `phi.rs` resolves every phi node into a copy at the end of the
    // predecessor, and `fold_into_definitions` gives the copy back where the
    // incoming value is calculated IN THE SAME block. In a loop with a
    // branch that is exactly not the case: the loop variable
    // is advanced at the top of the body, but the back edge
    // leaves the body at the bottom, behind the `if`. Measured on the
    // hot loop of the synthesis filter bank (667,440 iterations, four
    // running pointers, two accumulators), there therefore stood per value
    //
    //     mov %rbx,%rax           # copy, because the target has no slot
    //     add $0x2,%rax
    //     mov %rax,-0xa18(%rbp)   # into the frame
    //     ...
    //     mov -0xa18(%rbp),%rbx   # back on the back edge
    //
    // -- four instructions for what C does with `add $2,%rbx`.
    //
    // WHAT. The source of a copy and its target are put together into ONE interval
    // BEFORE the linear scan runs. Both thereby get
    // the same slot; `emit_bin` calculates right there (`load_full` writes
    // nothing if the value is already there) and the copy itself emits no
    // instruction -- all three copy paths in `emit_inst` check this.
    //
    // WHY BEFORE THE SCAN and not after: a `t` that the scan itself
    // has already put into a register can afterwards not be moved
    // without taking the neighbour's register away. Measured: the
    // after-the-fact version merged four values, this one eleven.
    //
    // WHEN IT IS ALLOWED. Three conditions, each individually necessary:
    //
    //  1. `t` is written EXACTLY ONCE and read EXACTLY ONCE, namely
    //     by this copy. A second reader would otherwise see a register
    //     that the back edge has long since turned further.
    //  2. Both have the same type (and thereby the same register class), and
    //     neither of the two has a special slot: an immediate value
    //     carries `Slot(0)` as a placeholder, a pool value stands
    //     in `.rodata`, a cell and an `alloca` lie elsewhere.
    //  3. `t` and `p` DO NOT INTERFERE (Chaitin): at no place at which
    //     the one is written does the other still live. The copy itself
    //     is excepted -- it is the reason for merging.
    //
    // Several sources per `p` are allowed as long as they do not interfere
    // with one another: an `if` in the loop body writes the
    // loop variable once in each branch, and the branches
    // exclude each other.
    let mut coalesced: HashMap<Val, Val> = HashMap::default();
    // NOT WITHOUT A FIXED POINT OF THE LIVENESS. Below the round limit of
    // `compute_live` the sets are possibly TOO SMALL -- and a
    // value that is wrongly assumed to be no longer alive would be
    // merged with one that overwrites it. The same caution as
    // with `exact_crossings`.
    let coal_scope_ok = match std::env::var("FIRN_COAL_ONLY") {
        Ok(v) => f.name.contains(&v),
        Err(_) => true,
    };
    if std::env::var_os("FIRN_NO_COALESCE").is_none() && live.converged && coal_scope_ok {
        let dbg = match std::env::var("FIRN_COAL_DBG") {
            Ok(x) => f.name.contains(&x),
            Err(_) => false,
        };
        // Collect the write sites ONCE. The first version walked the
        // whole function for every candidate -- in `bin/firnc1.fi`
        // that cost twelve percent of translation time for nothing.
        let mut defs: Vec<u32> = vec![0; nv];
        let mut defsites: HashMap<Val, Vec<(usize, usize)>> = HashMap::default();
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                if let Some(d) = i.dst {
                    if (d as usize) < nv {
                        defs[d as usize] += 1;
                        defsites.entry(d).or_default().push((bi, ii));
                    }
                }
            }
        }
        let read0 = count_reads(f);
        let coal_multi = std::env::var_os("FIRN_COAL_SINGLE").is_none();
        let np = f.params.len() as Val;
        let mut sources: HashMap<Val, Vec<Val>> = HashMap::default();
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                // ROUND TEMPO 10 -- THE TWO-OPERAND FORM IS ALSO A
                // COPY.
                //
                // `d = a * b` becomes `movaps d, a` + `mulps d, b` on SSE.
                // If `a` dies here, the copy is for nothing — the same
                // register for `a` and `d` turns it into a single
                // instruction. Measured in the MP3 decoder: `movaps xmm,xmm` stood
                // for 16.3 of 146.3 million instructions, that is eleven percent
                // of the whole program, and was thereby the biggest
                // single item overall.
                //
                // The conditions below are the same as for a real
                // copy; the most important one (`a` has exactly one reader)
                // is exactly the question "does `a` die here".
                let (t, p, two_address) = match (&i.op, i.dst) {
                    (Op::Copy { src }, Some(p)) => (*src, p, false),
                    (Op::Bin(op, a, _), Some(p))
                        if i.ty.is_float() && two_address_bin(*op) =>
                    {
                        (*a, p, true)
                    }
                    // WIN B: the integer two-operand forms (`mov d, a` + `xor d, b`)
                    // are copies just the same. Only operations that are really
                    // emitted as copy + op: bitwise ops, `sub` with a register
                    // operand, `imul` register form, constant shifts/rotates.
                    (Op::Bin(op, a, b), Some(p))
                        if !i.ty.is_float()
                            && i.ty != FTy::V128
                            && i.ty.bits() >= 32
                            && std::env::var_os("FIRN_NO_COAL_INT").is_none()
                            && match op {
                                BinOp::And | BinOp::Or | BinOp::Xor => true,
                                BinOp::Sub | BinOp::Mul => !alloc.imms.contains_key(b),
                                BinOp::Shl | BinOp::Shr | BinOp::Rotr32 | BinOp::Rotl => alloc.imms.contains_key(b),
                                _ => false,
                            } =>
                    {
                        if !live_after(f, &live, *a, bi, ii)
                            || !int_commutative_bin(*op)
                            || alloc.imms.contains_key(a)
                            || alloc.imms.contains_key(b)
                            || *a == *b
                            || live_after(f, &live, *b, bi, ii)
                        {
                            (*a, p, true)
                        } else {
                            (*b, p, true)
                        }
                    }
                    (Op::Un(UnOp::Neg, a), Some(p)) if i.ty.is_float() => (*a, p, true),
                    // ROUND WINA: an integer conversion whose source dies is a
                    // copy as well (`load_ext` writes nothing when source and
                    // target agree, or one in-place `movzx`).
                    (Op::Cast { src, from }, Some(p))
                        if !i.ty.is_float()
                            && !from.is_float()
                            && i.ty != FTy::Bool
                            && i.ty != FTy::V128
                            && *from != FTy::V128
                            && !alloc.imms.contains_key(src)
                            && std::env::var_os("FIRN_NO_COALESCE_INT").is_none() =>
                    {
                        (*src, p, true)
                    }
                    (Op::Simd { kind, args, .. }, Some(p))
                        if two_address_simd(*kind) && !args.is_empty() =>
                    {
                        (args[0], p, true)
                    }
                    _ => continue,
                };
                macro_rules! reject {
                    ($w:expr) => {{
                        if dbg {
                            eprintln!("COAL {} t=%{} p=%{} -> {}", f.name, t, p, $w);
                        }
                        continue;
                    }};
                }
                if t == p || t as usize >= nv || p as usize >= nv {
                    reject!("itself")
                }
                // ROUND TEMPO 10: a cut must not grow shut again.
                if f.no_coalesce.contains(&t) || f.no_coalesce.contains(&p) {
                    reject!("Schnitt")
                }
                // WIN B: a chain `a = x ^ y; b = a ^ z; c = b ^ w` merges all of
                // its links into one register. `t` may already be the target of
                // earlier merges (a representative) when this is a two-operand
                // form; its whole group then moves to `p` (checked below).
                let chain_ok = (two_address || std::env::var_os("FIRN_NO_COALCOPY").is_none())
                    && std::env::var_os("FIRN_NO_COAL_CHAIN").is_none();
                let param_src_ok = t < np
                    && p >= np
                    && !two_address
                    && !sse_class(f.val_ty(t))
                    && !defsites.contains_key(&t)
                    && !live.live_in.first().map_or(true, |l| l.get(p as usize).copied().unwrap_or(true))
                    && std::env::var_os("FIRN_NO_COAL_PARAM").is_none();
                if (t < np && !param_src_ok)
                    || coalesced.contains_key(&t)
                    || (sources.contains_key(&t) && !chain_ok)
                {
                    reject!("t already assigned")
                }
                let tgroup: Vec<Val> = sources.get(&t).cloned().unwrap_or_default();
                if coalesced.contains_key(&p) {
                    reject!("p is itself a source")
                }
                // (1) One write site, and the value is needed here for the
                // LAST time.
                //
                // For a real copy that is "exactly one reader" -- the copy
                // itself. For the two-operand form that would be too
                // strict: in the hot loop of the synthesis filter bank
                // the same vector is multiplied TWICE, and the second time it dies.
                // Exactly there the destination may inherit its register. The question is therefore not how often the value
                // is read, but whether it still lives AFTER this instruction.
                // ROUND TEMPO 13: with several write sites Chaitin's
                // rule is just as correct -- `interferes` checks EACH of them.
                // Until now every phi variable of a loop was left out.
                if defs[t as usize] != 1 && !coal_multi {
                    reject!("several write sites")
                }
                if two_address {
                    if live_after(f, &live, t, bi, ii) {
                        reject!("does not die here")
                    }
                } else if read0.get(t as usize).copied() != Some(1)
                    && std::env::var_os("FIRN_COAL_ENG").is_some()
                {
                    reject!("defs/reads")
                }
                // (2) same type, no special slot.
                let is_int_cast = matches!(i.op, Op::Cast { .. });
                if is_int_cast {
                    if sse_class(f.val_ty(t)) || sse_class(f.val_ty(p)) || f.val_ty(p) != i.ty {
                        reject!("Typ")
                    }
                } else if f.val_ty(t) != f.val_ty(p) || f.val_ty(t) != i.ty {
                    reject!("Typ")
                }
                if f.is_secret(t) || f.is_secret(p) {
                    reject!("secret")
                }
                if cells.contains_key(&t)
                    || cells.contains_key(&p)
                    || fconst.contains_key(&t)
                    || fconst.contains_key(&p)
                    || alloc.imms.contains_key(&t)
                    || alloc.imms.contains_key(&p)
                    || alloc.frame_addr.contains_key(&t)
                    || alloc.frame_addr.contains_key(&p)
                {
                    reject!("Sonderplatz")
                }
                // THE SAME BARRIER AS THE SCAN: whoever is not `fp_taugt` may
                // see no `xmm` -- otherwise some path of the generator
                // reads an SSE register as an integer register. Exactly that was the
                // bug from round TEMPO 1 (`tests/1452_f32_abi.fi`).
                if sse_class(f.val_ty(t)) && !(fp_ok[t as usize] && fp_ok[p as usize]) {
                    reject!("not suitable for xmm")
                }
                if start[t as usize] == usize::MAX || start[p as usize] == usize::MAX {
                    reject!("no interval")
                }
                // (3) no interference -- neither with `p` nor with a source
                // that `p` already has.
                if interferes(f, &live, &defsites, t, p, Some((bi, ii))) {
                    reject!("Stoerung")
                }
                // Members of `t`'s own group (earlier links of the chain).
                let group: Vec<Val> = sources.get(&t).cloned().unwrap_or_default();
                if group.iter().any(|&m| interferes(f, &live, &defsites, m, p, None)) {
                    reject!("group member interferes with p")
                }
                let taken = sources.entry(p).or_default();
                if taken.iter().any(|&u| interferes(f, &live, &defsites, u, t, None)) {
                    reject!("disturbs an already merged source")
                }
                if taken
                    .iter()
                    .any(|&u| group.iter().any(|&m| interferes(f, &live, &defsites, u, m, None)))
                {
                    reject!("disturbs an already merged source (group)")
                }
                if let Ok(n) = std::env::var("FIRN_COAL_N") {
                    if coalesced.len() >= n.parse::<usize>().unwrap_or(usize::MAX) {
                        reject!("limit FIRN_COAL_N")
                    }
                }
                if dbg {
                    eprintln!("COAL {} t=%{} p=%{} -> JA", f.name, t, p);
                }
                taken.push(t);
                taken.extend(group.iter().copied());
                sources.remove(&t);
                coalesced.insert(t, p);
                for m in group {
                    coalesced.insert(m, p);
                }
            }
        }
        // Put the intervals together: `p` carries from now on the lifetime,
        // the weight and the destroyed registers of BOTH values, `t` drops
        // out of the list. The weight is the reason it stands here and not
        // later -- a running pointer that is advanced in every iteration
        // is thereby as heavy as it really is.
        for (t, ptgt) in coalesced.iter() {
            let (tv, pv) = (*t as usize, *ptgt as usize);
            if start[tv] < start[pv] {
                start[pv] = start[tv];
            }
            if end[tv] > end[pv] {
                end[pv] = end[tv];
            }
            weight[pv] = weight[pv].saturating_add(weight[tv]);
            if let Some(x) = exact.as_mut() {
                x[pv] |= x[tv];
            }
            if holes {
                let tseg = std::mem::take(&mut segs[tv]);
                let merged = seg_union(&segs[pv], &tseg);
                segs[pv] = merged;
            }
            start[tv] = usize::MAX;
        }
    }

    let mut ivs: Vec<Iv> = Vec::new();
    for v in 0..nv {
        if start[v] == usize::MAX {
            st.no_interval += 1;
            continue;
        }
        if f.is_secret(v as Val) {
            st.secret += 1;
            continue; // secret values stay at the stack slot (SPEC §9.2)
        }
        if cells.contains_key(&(v as Val)) {
            continue; // is treated as a cell
        }
        if sse_class(f.val_ty(v as Val)) {
            continue; // ROUND XMM3: eigene Klasse, eigener Durchgang unten
        }
        if alloc.imms.contains_key(&(v as Val)) || alloc.frame_addr.contains_key(&(v as Val)) {
            continue; // needs no place at all
        }
        // Values whose place IS the memory (alloca addresses) may get a
        // register; their content keeps lying in the frame.
        let (s, e) = (start[v], end[v]);
        // The exact answer where it exists, the interval answer otherwise.
        // Both are safe; the exact one is only narrower.
        let mut killed = match &exact {
            Some(x) => x[v],
            None => rough(s, e),
        };
        if callsave_on && cs_int && killed & M_CALL != 0 {
            let c = call_cost(s, e);
            if c.saturating_mul(cs_k) < weight[v] {
                killed = rough_nc(s, e) | (killed & !M_CALL);
                // What does not come from a call stays: `rough_nc`
                // covers div/rep/select etc., the exact result without
                // the call bits what the control-flow analysis knew.
                save_set.insert(v as Val);
            }
        }
        if want_stats {
            st.ivs += 1;
            if rough(s, e) & M_CALL != 0 {
                st.cross_call += 1;
            }
            if killed & M_CALL != 0 {
                st.cross_call_exact += 1;
            }
        }
        ivs.push(Iv { val: v as Val, start: s, end: e, weight: weight[v], killed, is_cell: false });
    }
    for (&c, _) in cells.iter() {
        if fp_cells.contains(&c) {
            continue; // gehoert in die SSE-Klasse (siehe unten)
        }
        let cv = c as usize;
        if start[cv] == usize::MAX {
            continue;
        }
        // The cell has to sit in the register from the start of the function
        // to the last access (its content survives blocks without access).
        //
        // ROUND 90 TRIED THE TIGHTER ANSWER and threw it away again. A cell
        // does not live before its first access, and a variable in a loop is
        // read again after the back edge, so `[first access, last access]`
        // widened over the enclosing loops (`loop_ranges`/`widen_to_loops`
        // above, still there and still used by nothing else) is both correct
        // and much shorter: in `bench/firn/matmul.fi` it took `main` from
        // four promoted cells to six and from five lost to three, because
        // the three `alloc()` calls in the first ten instructions stopped
        // counting as "crossed" for counters that appear much later.
        //
        // It did not pay. Measured over eight benchmarks at `release-fast`
        // (`tools/bench90/icount.py`, instructions really executed):
        // statemachine -4.6 %, bytecount -0.9 %, matmul +5.8 %, everything
        // else identical to the instruction -- total -0.16 %. More cells in
        // registers, the same amount of work, and one clear loser. Round 90
        // is a round about a wrong-code bug; a register allocation change
        // that buys nothing is exactly the kind of thing that should not
        // ride along with it, so `release-fast` comes out of this round
        // BIT-IDENTICAL to what went in.
        let s = 0usize;
        let e = end[cv];
        let killed = rough(s, e);
        // Cells are almost always the hottest values: double the weight.
        // (Round 87: they are counted apart. A cell has to survive from the
        // start of the function to its last access, so `crosses_call` is
        // almost always true for it and always CORRECTLY so -- counting it
        // in with the value intervals would make the false-positive rate
        // look better than it is.)
        st.cell_ivs += 1;
        if holes {
            segs[cv] = vec![(s, e)];
        }
        ivs.push(Iv {
            val: c,
            start: s,
            end: e,
            weight: weight[cv].saturating_mul(2).max(1),
            killed,
            is_cell: true,
        });
    }
    ivs.sort_by_key(|i| (i.start, i.end, i.val));

    // ROUND XMM3 -- the floating-point values, collected separately. `fp_taugt`
    // says which come into question at all: a value only gets an
    // `xmm` if EVERY place that defines or reads it stands in the floating-point path
    // of the output. Everything else stays in its slot and is read
    // as before -- so no path in the generator can accidentally treat an
    // `xmm` as an integer register.
    let mut fp_ivs: Vec<Iv> = Vec::new();
    for v in 0..nv {
        if !sse_class(f.val_ty(v as Val)) || !fp_ok[v] {
            continue;
        }
        if fconst.contains_key(&(v as Val)) {
            continue; // lives in `.rodata`, needs no register (fpool.rs)
        }
        if start[v] == usize::MAX || f.is_secret(v as Val) {
            continue;
        }
        if cells.contains_key(&(v as Val)) || alloc.imms.contains_key(&(v as Val)) {
            continue;
        }
        let (sp, ep) = (start[v], end[v]);
        let killed = match &exact {
            Some(x) => x[v],
            None => rough(sp, ep),
        };
        // A call destroys every SSE register: then the slot stays --
        // unless storing at the call is cheaper (ROUND TEMPO 12).
        if killed & M_CALL != 0 {
            if !(callsave_on && call_cost(sp, ep).saturating_mul(cs_k) < weight[v]) {
                continue;
            }
            save_set.insert(v as Val);
        }
        fp_ivs.push(Iv { val: v as Val, start: sp, end: ep, weight: weight[v], killed: 0, is_cell: false });
    }
    // The floating-point CELLS: as above with the integer cells from the beginning of the
    // function to the last access (their content survives blocks without
    // access), double weight. All sixteen `xmm` are caller-saved --
    // if the lifetime crosses a call, the cell stays in the frame.
    for &c in fp_cells.iter() {
        let cv = c as usize;
        if start[cv] == usize::MAX {
            continue;
        }
        let e_end = end[cv];
        if rough(0, e_end) & M_CALL != 0 {
            continue;
        }
        if holes {
            segs[cv] = vec![(0, e_end)];
        }
        fp_ivs.push(Iv {
            val: c,
            start: 0,
            end: e_end,
            weight: weight[cv].saturating_mul(2).max(1),
            killed: 0,
            is_cell: true,
        });
    }
    fp_ivs.sort_by_key(|i| (i.start, i.end, i.val));
    // For debugging: FIRN_NO_FP_RA=1 leaves the floating-point values in their
    // slots, the rest of the path stays as it is.
    if std::env::var_os("FIRN_NO_FP_RA").is_some() {
        fp_ivs.clear();
    }

    // ROUND 87: the real register pressure. NOT `active.len()` -- `active`
    // only holds the intervals that got a register, so it can never exceed
    // twelve and would report "pressure 12" for a function that needs 900.
    // This is a sweep over the interval ends: how many intervals overlap at
    // the worst position of the function.
    if want_stats {
        let mut ev: Vec<(usize, i32)> = Vec::with_capacity(ivs.len() * 2);
        for i in ivs.iter() {
            if holes && !segs[i.val as usize].is_empty() {
                for &(a, z) in segs[i.val as usize].iter() {
                    ev.push((a, 1));
                    ev.push((z + 1, -1));
                }
                continue;
            }
            ev.push((i.start, 1));
            ev.push((i.end + 1, -1));
        }
        ev.sort_unstable();
        let mut cur = 0i32;
        for (_, d) in ev {
            cur += d;
            if cur as usize > st.max_live {
                st.max_live = cur as usize;
            }
        }
    }

    // ---- the linear scan itself ------
    //
    // Four pools, from the most restricted to the freest register. `fits`
    // checks whether a register tolerates the crossings of an interval.
    fn fits(iv: &Iv, r: &str) -> bool {
        let b = reg_bit(r);
        b != 0 && iv.killed & b == 0
    }
    /// Weight PER LENGTH -- what a register is really worth at this place.
    /// `FIRN_RA_SUMME=1` restores the old answer (the plain sum) for
    /// comparison.
    fn density(iv: &Iv) -> u64 {
        if std::env::var_os("FIRN_RA_SUMME").is_some() {
            return iv.weight;
        }
        let length = (iv.end.saturating_sub(iv.start) as u64).max(1);
        iv.weight.saturating_mul(64) / length
    }
    let mut free_saved: Vec<&'static str> = CALLEE_SAVED.to_vec();
    let mut free_temp: Vec<&'static str> = TEMP_REGS.to_vec();
    let mut free_arg: Vec<&'static str> = ARG_SPARE.to_vec();
    let mut free_div: Vec<&'static str> = DIV_SPARE.to_vec();
    let mut active: Vec<(Iv, &'static str)> = Vec::new();
    let mut assign: HashMap<Val, &'static str> = HashMap::default();
    let mut used_saved: Vec<&'static str> = Vec::new();
    let mut fp_assign: HashMap<Val, &'static str> = HashMap::default();

    let free = |r: &'static str,
                     free_saved: &mut Vec<&'static str>,
                     free_temp: &mut Vec<&'static str>,
                     free_arg: &mut Vec<&'static str>,
                     free_div: &mut Vec<&'static str>| {
        if TEMP_REGS.contains(&r) {
            free_temp.push(r);
        } else if ARG_SPARE.contains(&r) {
            free_arg.push(r);
        } else if DIV_SPARE.contains(&r) {
            free_div.push(r);
        } else {
            free_saved.push(r);
        }
    };

    // ROUND TEMPO 13: the scan with gaps. Instead of a list of active
    // intervals, every register holds the intervals it currently carries
    // (expired ones drop out as soon as the scan is past their end).
    // A register is free for `iv` if it fits (`fits`) and none of
    // its intervals shares a piece with `iv`. The order of the
    // preferences is that of the old scan: first the restricted registers,
    // the callee-saved last.
    if holes {
        // Safety net: an interval without pieces would collide with NOBODY
        // and share its register with everyone. Then the whole
        // interval counts in one piece.
        for iv in ivs.iter().chain(fp_ivs.iter()) {
            if segs[iv.val as usize].is_empty() {
                segs[iv.val as usize] = vec![(iv.start, iv.end)];
            }
        }
        let pref: Vec<&'static str> = TEMP_REGS
            .iter()
            .rev()
            .chain(DIV_SPARE.iter().rev())
            .chain(ARG_SPARE.iter().rev())
            .chain(CALLEE_SAVED.iter().rev())
            .copied()
            .collect();
        let mut on_reg: Vec<Vec<Iv>> = vec![Vec::new(); pref.len()];
        let arg_hint = call_arg_hints(f, &pref);
        let dens = |iv: &Iv| -> u64 {
            if std::env::var_os("FIRN_HOLES_SPAN").is_some() {
                return density(iv);
            }
            let l = seg_len(&segs[iv.val as usize]).max(1);
            iv.weight.saturating_mul(64) / l
        };
        for iv in ivs.iter().copied() {
            for l in on_reg.iter_mut() {
                l.retain(|a| a.end >= iv.start);
            }
            let sv = &segs[iv.val as usize];
            let mut pick: Option<usize> = None;
            // Whoever is here only because of the save at the call takes a
            // callee-saved register first (TEMPO 12) -- that costs nothing there.
            let order: Vec<usize> = if save_set.contains(&iv.val) {
                let mut o: Vec<usize> = (0..pref.len()).filter(|&k| CALLEE_SAVED.contains(&pref[k])).collect();
                o.extend((0..pref.len()).filter(|&k| !CALLEE_SAVED.contains(&pref[k])));
                o
            } else {
                (0..pref.len()).collect()
            };
            let order: Vec<usize> = match arg_hint.get(&iv.val) {
                Some(&h) => std::iter::once(h).chain(order.into_iter().filter(|&k| k != h)).collect(),
                None => order,
            };
            for &k in order.iter() {
                let r = &pref[k];
                if !fits(&iv, r) {
                    continue;
                }
                if on_reg[k].iter().any(|a| segs_meet(&segs[a.val as usize], sv)) {
                    continue;
                }
                pick = Some(k);
                break;
            }
            if let Some(k) = pick {
                let r = pref[k];
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                on_reg[k].push(iv);
                continue;
            }
            // Displacing: the register whose interfering intervals
            // together are worth the least -- and only if EACH of them is
            // less dense than `iv`.
            let di = dens(&iv);
            let mut best: Option<(usize, u64)> = None;
            for (k, r) in pref.iter().enumerate() {
                if !fits(&iv, r) {
                    continue;
                }
                let mut sum: u64 = 0;
                let mut ok = true;
                for a in on_reg[k].iter() {
                    if segs_meet(&segs[a.val as usize], sv) {
                        let da = dens(a);
                        if da >= di {
                            ok = false;
                            break;
                        }
                        sum = sum.saturating_add(da);
                    }
                }
                if ok && best.map(|(_, b)| sum < b).unwrap_or(true) {
                    best = Some((k, sum));
                }
            }
            if let Some((k, _)) = best {
                let r = pref[k];
                let mut keep: Vec<Iv> = Vec::new();
                for a in on_reg[k].drain(..) {
                    if segs_meet(&segs[a.val as usize], sv) {
                        assign.remove(&a.val);
                        st.evicted += 1;
                    } else {
                        keep.push(a);
                    }
                }
                on_reg[k] = keep;
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                on_reg[k].push(iv);
                continue;
            }
            if iv.killed & M_CALL != 0 {
                st.lost_call += 1;
            } else {
                st.lost_plain += 1;
            }
        }
    } else {
    for iv in ivs.iter().copied() {
        // Release intervals that have expired.
        //
        // ROUND 49 — `<` RATHER THAN `<=`, A SOUNDNESS BUG.
        //
        // The intervals are CLOSED: `crosses_call` checks `s <= p && p <= e`.
        // Two closed intervals [a,b] and [c,d] with a <= c therefore overlap
        // exactly when c <= b — and then they must NOT be given the same
        // register.
        //
        // With `<=` an interval ending at p was released as soon as the next
        // one BEGAN at p. In a classic linear scan that is allowed, because
        // there "end" is the last USE and "start" is the DEFINITION of the
        // same instruction (read first, then write). Here that assumption
        // does not hold: the interval bounds come from `live_in`/
        // `live_out` at BLOCK BOUNDARIES as well. A value that lives from a block
        // placed later on across an earlier one thus gets the block start as
        // its beginning — and shared the register with a value defined
        // exactly there.
        //
        // MEASURED on tests/820_gc_finalizer.fi (`release-fast` only, so with
        // register allocation only): `%355 = z + 24` had the interval
        // [175,356], `%135 = call gc_collect()` the interval [175,175].
        // Both got `r12`; at run time the path bb45 (definition of %355) ->
        // bb46 -> bb21 (`mov r12, rax`) -> ... -> bb49 (`mov r8, [r12]`) ran,
        // and the program died with a memory access fault.
        //
        // The bug is OLDER than round 49: six lines of dummy code in
        // `gc_collect` suffice to trigger it with the compiler of the base
        // (cc1710f). Round 49 merely ran into it. With `<` the allocation is
        // minimally tighter; the measurement is in docs/ROUND49.md §3.
        let mut k = 0;
        while k < active.len() {
            if active[k].0.end < iv.start {
                let (_, r) = active.remove(k);
                free(r, &mut free_saved, &mut free_temp, &mut free_arg, &mut free_div);
            } else {
                k += 1;
            }
        }
        // fill the restricted pools first, callee-saved last (it costs
        // prologue/epilogue) — unless the interval crosses a call, in which
        // case only callee-saved ones come into question.
        // `rposition` keeps the old `pop()` preference (the last free
        // register of a pool) wherever the whole pool fits, and skips exactly
        // the registers this interval may not have.
        let take = |pool: &mut Vec<&'static str>| -> Option<&'static str> {
            pool.iter().rposition(|r| fits(&iv, r)).map(|k| pool.remove(k))
        };
        // MEASURED, round 90: letting a cell ask the callee-saved pool FIRST
        // (it lives long, and the four temp registers are what the short
        // lived values around it have) reads well and does nothing --
        // statemachine 691.2 -> 699.6 million instructions, matmul unchanged
        // (tools/bench90/icount.py). So the order stays one order for
        // everybody: the cheap registers first, the ones that cost a push
        // and a pop last.
        // ROUND TEMPO 12: whoever crosses a call and is here only because of
        // the save at the call takes a callee-saved register FIRST
        // -- that costs nothing at the call.
        let pick = if save_set.contains(&iv.val) {
            take(&mut free_saved)
                .or_else(|| take(&mut free_temp))
                .or_else(|| take(&mut free_div))
                .or_else(|| take(&mut free_arg))
        } else {
            take(&mut free_temp)
                .or_else(|| take(&mut free_div))
                .or_else(|| take(&mut free_arg))
                .or_else(|| take(&mut free_saved))
        };
        match pick {
            Some(r) => {
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                active.push((iv, r));
            }
            None => {
                // Spilling: the active interval with the SMALLEST weight
                // (uses x loop depth) clears the register. At equal weight
                // the later end decides.
                //
                // ROUND TEMPO 10 -- DENSITY INSTEAD OF SUM.
                // The sum favours long intervals: a value with fifty
                // uses scattered over the whole function beats
                // one with three in the innermost loop, although it occupies its
                // register the whole time and the other would need it only briefly.
                // What should count is weight PER LENGTH.
                let mut worst: Option<usize> = None;
                for (k, (a, r)) in active.iter().enumerate() {
                    if !fits(&iv, r) {
                        continue; // this register does not help us
                    }
                    let better = match worst {
                        None => true,
                        Some(w) => (density(a), usize::MAX - a.end)
                            < (density(&active[w].0), usize::MAX - active[w].0.end),
                    };
                    if better {
                        worst = Some(k);
                    }
                }
                if let Some(w) = worst {
                    if density(&active[w].0) < density(&iv) {
                        let (old, r) = active.remove(w);
                        assign.remove(&old.val);
                        assign.insert(iv.val, r);
                        active.push((iv, r));
                        st.evicted += 1;
                        continue;
                    }
                }
                // otherwise this value stays in the stack slot
                if iv.killed & M_CALL != 0 {
                    st.lost_call += 1;
                } else {
                    st.lost_plain += 1;
                }
            }
        }
    }

    }

    // ---- ROUND XMM3: the same pass once more, for the SSE class ---------
    //
    // It is simpler than the upper one: all twelve registers are
    // equivalent (none is an argument, division or callee-saved
    // register), and what crosses a call has already been sorted out above.
    {
        let mut free_fp: Vec<&'static str> = FP_POOL.to_vec();
        let mut active_fp: Vec<(Iv, &'static str)> = Vec::new();
        if holes {
            // ROUND TEMPO 13: the same gaps for the SSE class.
            let mut on_fp: Vec<Vec<Iv>> = vec![Vec::new(); FP_POOL.len()];
            for iv in fp_ivs.iter().copied() {
                for l in on_fp.iter_mut() {
                    l.retain(|a| a.end >= iv.start);
                }
                let sv = &segs[iv.val as usize];
                let mut pick: Option<usize> = None;
                for k in (0..FP_POOL.len()).rev() {
                    if !on_fp[k].iter().any(|a| segs_meet(&segs[a.val as usize], sv)) {
                        pick = Some(k);
                        break;
                    }
                }
                if pick.is_none() {
                    let mut best: Option<(usize, u64)> = None;
                    for k in (0..FP_POOL.len()).rev() {
                        let mut sum: u64 = 0;
                        let mut ok = true;
                        for a in on_fp[k].iter() {
                            if segs_meet(&segs[a.val as usize], sv) {
                                if a.weight >= iv.weight {
                                    ok = false;
                                    break;
                                }
                                sum = sum.saturating_add(a.weight);
                            }
                        }
                        if ok && best.map(|(_, b)| sum < b).unwrap_or(true) {
                            best = Some((k, sum));
                        }
                    }
                    if let Some((k, _)) = best {
                        let mut keep: Vec<Iv> = Vec::new();
                        for a in on_fp[k].drain(..) {
                            if segs_meet(&segs[a.val as usize], sv) {
                                fp_assign.remove(&a.val);
                            } else {
                                keep.push(a);
                            }
                        }
                        on_fp[k] = keep;
                        pick = Some(k);
                    }
                }
                if let Some(k) = pick {
                    fp_assign.insert(iv.val, FP_POOL[k]);
                    on_fp[k].push(iv);
                }
            }
        } else {
        for iv in fp_ivs.iter().copied() {
            let mut k = 0;
            while k < active_fp.len() {
                if active_fp[k].0.end < iv.start {
                    let (_, r) = active_fp.remove(k);
                    free_fp.push(r);
                } else {
                    k += 1;
                }
            }
            match free_fp.pop() {
                Some(r) => {
                    fp_assign.insert(iv.val, r);
                    active_fp.push((iv, r));
                }
                None => {
                    // Displacement by weight, as above.
                    let mut worst: Option<usize> = None;
                    for (k, (a, _)) in active_fp.iter().enumerate() {
                        let better = match worst {
                            None => true,
                            Some(w) => (a.weight, usize::MAX - a.end)
                                < (active_fp[w].0.weight, usize::MAX - active_fp[w].0.end),
                        };
                        if better {
                            worst = Some(k);
                        }
                    }
                    if let Some(w) = worst {
                        if active_fp[w].0.weight < iv.weight {
                            let (old, r) = active_fp.remove(w);
                            fp_assign.remove(&old.val);
                            fp_assign.insert(iv.val, r);
                            active_fp.push((iv, r));
                        }
                    }
                }
            }
        }
        }
    }

    if want_stats {
        for c in cells.keys() {
            if !assign.contains_key(c) {
                st.cells_lost += 1;
            }
        }
        alloc.stats = Some(st);
    }
    // enter the result
    for (v, r) in fp_assign.iter() {
        if fp_cells.contains(v) {
            alloc.cells.insert(*v, r);
            if let Some(t) = cells.get(v) {
                alloc.cell_ty.insert(*v, *t);
            }
        } else {
            alloc.locs[*v as usize] = Loc::Reg(r);
        }
    }
    for (v, r) in assign.iter() {
        if cells.contains_key(v) {
            alloc.cells.insert(*v, r);
            if let Some(t) = cells.get(v) {
                alloc.cell_ty.insert(*v, *t);
            }
        } else {
            alloc.locs[*v as usize] = Loc::Reg(r);
        }
    }
    alloc.fconst = fconst;
    let read = count_reads(f);
    let mut nbuf = Vec::new();
    if std::env::var("FIRN_NO_ALIAS").is_err() {
    // ---- cell alias (round 40) -----------------------------------------
    // `d = load c` with exactly ONE use in the same block, before which the
    // cell is not written: d needs no place of its own, its value is already
    // in the cell register. The load disappears during emission, the use
    // reads the cell register directly through `loc()` — that strikes three
    // quarters of the `mov r9, r15` copies in front of every use of the
    // loop counter (hottest loop of `decode`: 3 copies per iteration,
    // 33.5 M iterations in the realweb run).
    for b in &f.blocks {
        for (ii, inst) in b.insts.iter().enumerate() {
            let (addr, d) = match (&inst.op, inst.dst) {
                (Op::Load { addr }, Some(d)) => (*addr, d),
                _ => continue,
            };
            // ROUND XMM3: the alias says "the value is already in the
            // cell register" -- that is an INTEGER register. For a
            // floating-point value that would be a confusion of the register classes.
            if f.val_ty(d).is_float() {
                continue;
            }
            // ROUND TEMPO 8: do NOT alias a merged source. The
            // alias omits the load entirely ("the value is already in the
            // cell register") -- the slot with which it was merged
            // would then never get it.
            if coalesced.contains_key(&d) || coalesced.values().any(|q| *q == d) {
                continue;
            }
            // FULL WIDTH ONLY: at 8/16/32 bits the load pulls the relevant bits
            // out via movzx/mov32 — the cell register contains leftovers in the
            // upper part, and an alias would read them along (round 40, failure
            // picture 211_generic_struct/430_ct_select/416_error_output).
            if inst.ty.bits().max(8) != 64 {
                continue;
            }
            let rc = match alloc.cells.get(&addr) {
                Some(r) => *r,
                None => continue,
            };
            let needs = read.get(d as usize).copied().unwrap_or(0) as usize;
            if needs == 0 {
                continue;
            }
            // ALL uses must lie in this block before the cell is written
            // again (with several uses the alias strikes every copy
            // nonetheless, say the counter as index for source AND target
            // in the copy loop of the decoder).
            let mut found = 0usize;
            let mut ok = false;
            // ROUND 41: the cell register must not be written by ANY other
            // value between the load and the last use. The allocator did not
            // know about the lifetime extended by the alias and was allowed
            // to hand `rc` to a value whose span does not overlap that of the
            // cell value — then something foreign is in it when reading.
            // Failure picture: `43 - start` in bin/print.fi (`print_binop`)
            // turned into `43 - &tab[start]`, because `lea` wrote the address
            // into exactly that register; the length ran below zero and
            // `buf_grow` spun forever (endless loop in .astdump on every
            // `||`).
            let mut destroys = false;
            for nj in b.insts.iter().skip(ii + 1) {
                nbuf.clear();
                nj.op.uses(&mut nbuf);
                found += nbuf.iter().filter(|u| **u == d).count();
                if let Some(d2) = nj.dst {
                    if d2 != d && used_register(&alloc, d2, rc) {
                        destroys = true;
                        break;
                    }
                }
                // A call destroys all caller-saved registers; the cell
                // value then sits only in the frame, not in the
                // register. (Failure picture: bin/layoutdump.fi crashed
                // in `intern_find` with t=0.)
                if matches!(nj.op, Op::Call { .. } | Op::CallIndirect { .. } | Op::Syscall { .. } | Op::ThreadSpawn { .. })
                    && !CALLEE_SAVED.contains(&rc)
                {
                    destroys = true;
                    break;
                }
                if matches!(nj.op, Op::Store { addr: a2, .. } if a2 == addr) {
                    break; // after that the value loaded is stale
                }
            }
            if destroys {
                continue;
            }
            if found == needs {
                ok = true;
            } else {
                // A remaining use can sit in the terminator (brcond/ret).
                // Switch NOT: that one expects the value in the frame
                // (codegen_switch).
                let in_term = match &b.term {
                    Term::BrCond { cond, .. } if *cond == d => 1,
                    Term::Ret(Some(v)) if *v == d => 1,
                    _ => 0,
                };
                ok = found + in_term == needs && in_term > 0;
            }
            if ok {
                alloc.alias.insert(d, rc);
                alloc.alias_src.insert(d, addr);
            }
        }
    }

    }
    if std::env::var("FIRN_NO_INPLACE").is_err() {
    // ---- cell update on the spot (round 40) -----------------------------
    // `d1 = load c` (alias), `v = d1 + k`, `store c, v` with one use each:
    // v gets the cell register as its place — the emission then computes
    // directly in the cell register (`lea r15, [r15+1]`) and the store
    // disappears. Condition: between the definition of v and the store the
    // cell is neither read nor written (otherwise a reader in between would
    // see the new value too early) and no call separates the two. No ALIAS
    // value of the same cell may still be outstanding in that window either
    // (its use expects the old content, which would already have been
    // overwritten).
    for b in &f.blocks {
        for (ii, inst) in b.insts.iter().enumerate() {
            let (a, k, v) = match (&inst.op, inst.dst) {
                (Op::Bin(BinOp::Add | BinOp::Sub, a, k), Some(v)) => (*a, *k, v),
                _ => continue,
            };
            let (rc, cell) = match (alloc.alias.get(&a), alloc.alias_src.get(&a)) {
                (Some(r), Some(z)) => (*r, *z),
                _ => continue,
            };
            if alloc.imm(k).is_none()
                || read.get(v as usize).copied().unwrap_or(0) != 1
                || f.is_secret(v)
                // ROUND TEMPO 10: merged values already have their slot;
                // a second path that hands it out breaks it.
                || coalesced.contains_key(&v)
                || coalesced.values().any(|q| *q == v)
            {
                continue;
            }
            let mut ok = false;
            for (jj, nj) in b.insts.iter().enumerate().skip(ii + 1) {
                match &nj.op {
                    Op::Store { addr: a2, val } if *a2 == cell => {
                        ok = *val == v;
                        break;
                    }
                    Op::Load { addr: a2 } if *a2 == cell => break,
                    Op::Call { .. }
                    | Op::CallIndirect { .. }
                    | Op::Syscall { .. }
                    | Op::ThreadSpawn { .. } => break,
                    _ => {}
                }
                // is the use of an alias value of the same cell still
                // outstanding? That one expects the OLD content.
                nbuf.clear();
                nj.op.uses(&mut nbuf);
                if nbuf.iter().any(|u| {
                    *u != a && alloc.alias_src.get(u) == Some(&cell)
                }) {
                    break;
                }
                let _ = jj;
            }
            if ok {
                alloc.locs[v as usize] = Loc::Reg(rc);
            }
        }
    }

    }

    // ---- ROUND TEMPO 8, SECOND PART: enter the merge -------------------
    // `t` gets the slot of `p`. Only NOW, after the alias path and the
    // cell path -- both hand out slots of their own and would otherwise
    // overwrite the merge again.
    // ONLY IF `p` HAS REALLY GOT A REGISTER.
    //
    // Otherwise two values would share ONE FRAME SLOT. That brings nothing
    // (measured: zero instructions) and breaks the paths that give a value
    // WITHOUT a register a slot after all -- above all the
    // floating-point handover `fp_handover`, which puts a value with exactly one
    // reader into `xmm2` instead of the frame. The copy would then have
    // believed that source and destination are the same slot, and emitted nothing,
    // while the value stood in `xmm2` and nobody stored it.
    for (t, ptgt) in coalesced.iter() {
        match alloc.loc(*ptgt) {
            Loc::Reg(r) => alloc.locs[*t as usize] = Loc::Reg(r),
            // ROUND TEMPO 10 -- ALSO TWO FRAME SLOTS, BUT ONLY FOR
            // INTEGERS.
            //
            // In `l3_huffman` almost nothing gets a register (maxlive=63
            // at fourteen), and the copies of the back edge stand there as
            // TWO instructions: `mov rax,[source]` + `mov [target],rax`.
            // If both share the same slot, the copy drops out entirely.
            //
            // For floating-point numbers that is FORBIDDEN, because of
            // `fp_handover`: it puts a value without a register with exactly
            // one reader into `xmm2`, instead of storing it. The copy would
            // then have believed that source and destination are the same slot, and
            // emitted nothing -- while the value never came into the frame.
            // That is exactly what `tests/1182_layout_float_probe.fi` died of in TEMPO 8.
            Loc::Slot(off) => {
                if !sse_class(f.val_ty(*t)) {
                    alloc.locs[*t as usize] = Loc::Slot(off);
                }
            }
        }
    }


    // Frame including save slots for the callee-saved registers in use
    used_saved.sort_unstable();
    let (frame, slots) = layout(f, used_saved.len() as u64);
    alloc.frame = frame;
    alloc.saved = used_saved.iter().copied().zip(slots.iter().map(|(_, o)| *o)).collect();

    // ROUND TEMPO 12: the saves per call. Only values from `save_set`
    // that really kept a caller-saved register, and only at
    // calls really inside their interval. The interval is a
    // superset of the lifetime; a value that is already dead at the call is
    // saved for nothing, but never wrongly: the register belongs to it alone
    // over the whole interval.
    //
    // ONE EXCEPTION is mandatory: the target of the call. If it is merged with
    // a saved value (`x = f(x)` in a loop), it stands
    // in the same register, and restoring would overwrite the result.
    // ROUND TK2: which value owns the slot named in a save entry (the frame
    // is compacted below, and the entries have to follow their values).
    let mut save_owner: HashMap<u64, Val> = HashMap::default();
    if !save_set.is_empty() {
        let mut sv: Vec<Val> = save_set.iter().copied().collect();
        sv.sort_unstable();
        for &(p, _, bi, ii) in calls.iter() {
            let dst_reg = f.blocks[bi].insts[ii].dst.and_then(|d| match alloc.loc(d) {
                Loc::Reg(r) => Some(r),
                _ => None,
            });
            let mut list: Vec<(&'static str, u64, FTy)> = Vec::new();
            for &v in &sv {
                let vi = v as usize;
                // With gaps (TEMPO 13) the register belongs to the value only
                // on its pieces -- saving happens only where the call
                // really lies IN a piece. Otherwise the
                // restore could overwrite another value.
                let inside = if holes {
                    // `a <= p`: a piece that begins AT the call lives into
                    // the block (block start == place of the call).
                    // If the value is the target of the call, the exception
                    // `dst_reg` below catches that.
                    segs[vi].iter().any(|&(a, z)| a <= p && p < z)
                } else {
                    start[vi] < p && p < end[vi]
                };
                if std::env::var_os("FIRN_CS_DBG").is_some() {
                    eprintln!("CSDBG {} call@{} v=%{} inside={} loc={:?} segs={:?} off={:?}", f.name, p, v, inside, alloc.loc(v), segs[vi], alloc.frame.slot.get(vi));
                }
                if !inside {
                    continue;
                }
                let r = match alloc.loc(v) {
                    Loc::Reg(r) => r,
                    _ => continue,
                };
                if CALLEE_SAVED.contains(&r) || Some(r) == dst_reg {
                    continue;
                }
                if list.iter().any(|(q, _, _)| *q == r) {
                    continue;
                }
                let off = alloc.frame.slot.get(vi).copied().unwrap_or(0);
                if off == 0 {
                    continue;
                }
                list.push((r, off, f.val_ty(v)));
                save_owner.insert(off, v);
            }
            if !list.is_empty() {
                alloc.call_saves.insert((bi, ii), list);
            }
        }
    }
    // ROUND TK2: the value slots by lifetime. Only when the liveness reached
    // its fixed point (below the round limit its sets may be too small).
    if live.converged && ra_compact_enabled() {
        compact_frame(f, &mut alloc, &live, &used_saved, &save_owner);
    }
    alloc
}
