// SPDX-License-Identifier: MPL-2.0
//! Merging copies: source and target of a copy get one interval before the scan.

use super::*;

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
impl Scan<'_> {
    pub(super) fn coalesce_copies(&mut self) {
        let f = self.f;
        // NOT WITHOUT A FIXED POINT OF THE LIVENESS. Below the round limit of
        // `compute_live` the sets are possibly TOO SMALL -- and a
        // value that is wrongly assumed to be no longer alive would be
        // merged with one that overwrites it. The same caution as
        // with `exact_crossings`.
        let scope_ok = match std::env::var("FIRN_COAL_ONLY") {
            Ok(v) => f.name.contains(&v),
            Err(_) => true,
        };
        if std::env::var_os("FIRN_NO_COALESCE").is_some() || !self.live.converged || !scope_ok {
            return;
        }
        let dbg = match std::env::var("FIRN_COAL_DBG") {
            Ok(x) => f.name.contains(&x),
            Err(_) => false,
        };
        let mut groups = Groups::new(f);
        // A value is the source of one merge only: a copy behind a loop must not claim the
        // accumulator before the copies inside the loop had their turn.
        for bi in deepest_loops_first(f) {
            for (ii, i) in f.blocks[bi].insts.iter().enumerate() {
                let Some((t, p, two_address)) = self.copy_like(&groups, i, bi, ii) else {
                    continue;
                };
                let verdict = self.may_merge(&mut groups, i, (bi, ii), t, p, two_address);
                if dbg {
                    eprintln!("COAL {} t=%{} p=%{} -> {}", f.name, t, p, verdict.err().unwrap_or("yes"));
                }
                if verdict.is_ok() {
                    self.merge(&mut groups, t, p);
                }
            }
        }
        self.join_intervals();
    }

    /// Source and target if `i` is a copy or is emitted as "copy + operation";
    /// the flag says which of the two.
    fn copy_like(&self, groups: &Groups, i: &Inst, bi: usize, ii: usize) -> Option<(Val, Val, bool)> {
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
        Some(match (&i.op, i.dst) {
            (Op::Copy { src }, Some(p)) => (*src, p, false),
            (Op::Bin(op, a, b), Some(p))
                if i.ty.is_float() && two_address_bin(*op) =>
            {
                (self.in_place_operand(groups, *op, *a, *b, (bi, ii)), p, true)
            }
            // WIN B: the integer two-operand forms (`mov d, a` + `xor d, b`)
            // are copies just the same. Only operations that are really
            // emitted as copy + op: bitwise ops, `sub` with a register
            // operand, `imul` register form, shifts and rotates (`shift.rs`).
            (Op::Bin(op, a, b), Some(p))
                if !i.ty.is_float()
                    && !i.ty.is_vector()
                    && i.ty.bits() >= 32
                    && std::env::var_os("FIRN_NO_COAL_INT").is_none()
                    && match op {
                        BinOp::And | BinOp::Or | BinOp::Xor => true,
                        BinOp::Shl | BinOp::Shr | BinOp::Rotr32 | BinOp::Rotl => true,
                        BinOp::Sub => !self.alloc.imms.contains_key(b),
                        BinOp::Mul => self.alloc.imms.get(b).map_or(true, |k| shifts_in_place(*k, i.ty)),
                        // `div_const.rs`: `d = x - q * k`, the target is written last
                        BinOp::Rem => self.alloc.imms.contains_key(b),
                        _ => false,
                    } =>
            {
                if self.alloc.imms.contains_key(a) || self.alloc.imms.contains_key(b) {
                    (*a, p, true)
                } else {
                    (self.in_place_operand(groups, *op, *a, *b, (bi, ii)), p, true)
                }
            }
            // `checked_direct`: `add d, b` + `jo`; its panic arm gets `a` back out of `d`.
            (Op::CheckedBin { op: BinOp::Add | BinOp::Sub, a, .. }, Some(p))
                if i.ty.bits() >= 32 && !self.alloc.imms.contains_key(a) =>
            {
                (*a, p, true)
            }
            (Op::Un(UnOp::Neg, a), Some(p)) if i.ty.is_float() => (*a, p, true),
            // ROUND WINA: an integer conversion whose source dies is a
            // copy as well (`load_ext` writes nothing when source and
            // target agree, or one in-place `movzx`).
            (Op::Cast { src, from }, Some(p))
                if !i.ty.is_float()
                    && !from.is_float()
                    && i.ty != FTy::Bool
                    && !i.ty.is_vector()
                    && !from.is_vector()
                    && !self.alloc.imms.contains_key(src)
                    && std::env::var_os("FIRN_NO_COALESCE_INT").is_none() =>
            {
                (*src, p, true)
            }
            (Op::Simd { kind, args, .. }, Some(p))
                if two_address_simd(*kind) && !args.is_empty() =>
            {
                (args[0], p, true)
            }
            _ => return None,
        })
    }

    /// The operand a two-operand form computes into. Commutative operators may take the second
    /// one: when only it dies here, or when it is the loop variable the result flows back to
    /// (`zi = 2.0 * zr * zi + ci` then needs no copy on the back edge).
    fn in_place_operand(&self, groups: &Groups, op: BinOp, a: Val, b: Val, at: (usize, usize)) -> Val {
        let dies = |v: Val| !live_after(self.f, &self.live, v, at.0, at.1);
        if a == b || !commutative(op) || !dies(b) {
            return a;
        }
        let carried = |v: Val| groups.defs.get(v as usize).is_some_and(|&n| n > 1);
        if !dies(a) || (carried(b) && !carried(a)) {
            b
        } else {
            a
        }
    }

    fn may_merge(
        &self,
        groups: &mut Groups,
        i: &Inst,
        at: (usize, usize),
        t: Val,
        p: Val,
        two_address: bool,
    ) -> Result<(), &'static str> {
        let f = self.f;
        let nv = self.nv;
        if t == p || t as usize >= nv || p as usize >= nv {
            return Err("itself");
        }
        // ROUND TEMPO 10: a cut must not grow shut again.
        if f.no_coalesce.contains(&t) || f.no_coalesce.contains(&p) {
            return Err("cut");
        }
        // WIN B: a chain `a = x ^ y; b = a ^ z; c = b ^ w` merges all of
        // its links into one register. `t` may already be the target of
        // earlier merges (a representative) when this is a two-operand
        // form; its whole group then moves to `p` (checked below).
        let chain_ok = (two_address || std::env::var_os("FIRN_NO_COALCOPY").is_none())
            && std::env::var_os("FIRN_NO_COAL_CHAIN").is_none();
        let param_src_ok = t < groups.np
            && p >= groups.np
            && !two_address
            && !sse_class(f.val_ty(t))
            && !groups.defsites.contains_key(&t)
            && !self.live.live_in.first().map_or(true, |l| l.get(p as usize).copied().unwrap_or(true))
            && std::env::var_os("FIRN_NO_COAL_PARAM").is_none();
        if (t < groups.np && !param_src_ok)
            || self.coalesced.contains_key(&t)
            || (groups.sources.contains_key(&t) && !chain_ok)
        {
            return Err("t already assigned");
        }
        if self.coalesced.contains_key(&p) {
            return Err("p is itself a source");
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
        if groups.defs[t as usize] != 1 && !groups.multi {
            return Err("several write sites");
        }
        if two_address {
            if live_after(f, &self.live, t, at.0, at.1) {
                return Err("does not die here");
            }
        } else if groups.read0.get(t as usize).copied() != Some(1)
            && std::env::var_os("FIRN_COAL_ENG").is_some()
        {
            return Err("defs/reads");
        }
        // (2) same type, no special slot.
        let is_int_cast = matches!(i.op, Op::Cast { .. });
        if is_int_cast {
            if sse_class(f.val_ty(t)) || sse_class(f.val_ty(p)) || f.val_ty(p) != i.ty {
                return Err("type");
            }
        } else if f.val_ty(t) != f.val_ty(p) || f.val_ty(t) != i.ty {
            return Err("type");
        }
        if f.is_secret(t) || f.is_secret(p) {
            return Err("secret");
        }
        if self.cells.contains_key(&t)
            || self.cells.contains_key(&p)
            || self.fconst.contains_key(&t)
            || self.fconst.contains_key(&p)
            || self.alloc.imms.contains_key(&t)
            || self.alloc.imms.contains_key(&p)
            || self.alloc.frame_addr.contains_key(&t)
            || self.alloc.frame_addr.contains_key(&p)
        {
            return Err("special slot");
        }
        // THE SAME BARRIER AS THE SCAN: whoever is not `fp_taugt` may
        // see no `xmm` -- otherwise some path of the generator
        // reads an SSE register as an integer register. Exactly that was the
        // bug from round TEMPO 1 (`tests/1452_f32_abi.fi`).
        if sse_class(f.val_ty(t)) && !(self.fp_ok[t as usize] && self.fp_ok[p as usize]) {
            return Err("not suitable for xmm");
        }
        if self.spans.start[t as usize] == usize::MAX || self.spans.start[p as usize] == usize::MAX {
            return Err("no interval");
        }
        // (3) no interference -- neither with `p` nor with a source
        // that `p` already has.
        if interferes(f, &self.live, &groups.defsites, t, p, Some(at)) {
            return Err("interferes");
        }
        // Members of `t`'s own group (earlier links of the chain).
        let group: Vec<Val> = groups.sources.get(&t).cloned().unwrap_or_default();
        if group.iter().any(|&m| interferes(f, &self.live, &groups.defsites, m, p, None)) {
            return Err("group member interferes with p");
        }
        let taken = groups.sources.entry(p).or_default();
        if taken.iter().any(|&u| interferes(f, &self.live, &groups.defsites, u, t, None)) {
            return Err("disturbs an already merged source");
        }
        if taken
            .iter()
            .any(|&u| group.iter().any(|&m| interferes(f, &self.live, &groups.defsites, u, m, None)))
        {
            return Err("disturbs an already merged source (group)");
        }
        if let Ok(n) = std::env::var("FIRN_COAL_N") {
            if self.coalesced.len() >= n.parse::<usize>().unwrap_or(usize::MAX) {
                return Err("limit FIRN_COAL_N");
            }
        }
        Ok(())
    }

    fn merge(&mut self, groups: &mut Groups, t: Val, p: Val) {
        let group = groups.sources.remove(&t).unwrap_or_default();
        let taken = groups.sources.entry(p).or_default();
        taken.push(t);
        taken.extend(group.iter().copied());
        self.coalesced.insert(t, p);
        for m in group {
            self.coalesced.insert(m, p);
        }
    }

    // Put the intervals together: `p` carries from now on the lifetime,
    // the weight and the destroyed registers of BOTH values, `t` drops
    // out of the list. The weight is the reason it stands here and not
    // later -- a running pointer that is advanced in every iteration
    // is thereby as heavy as it really is.
    fn join_intervals(&mut self) {
        for (t, ptgt) in self.coalesced.iter() {
            let (tv, pv) = (*t as usize, *ptgt as usize);
            if self.spans.start[tv] < self.spans.start[pv] {
                self.spans.start[pv] = self.spans.start[tv];
            }
            if self.spans.end[tv] > self.spans.end[pv] {
                self.spans.end[pv] = self.spans.end[tv];
            }
            self.spans.weight[pv] = self.spans.weight[pv].saturating_add(self.spans.weight[tv]);
            if let Some(x) = self.exact.as_mut() {
                x[pv] |= x[tv];
            }
            if self.holes {
                let tseg = std::mem::take(&mut self.segs[tv]);
                let merged = seg_union(&self.segs[pv], &tseg);
                self.segs[pv] = merged;
            }
            self.spans.start[tv] = usize::MAX;
        }
    }
}

/// Does `x * k` become `mov` + `shl`? The small factors are one `lea` with a free target.
fn shifts_in_place(k: i64, ty: FTy) -> bool {
    k > 1 && k & (k - 1) == 0 && (k > 8 || ty.bits() == 32)
}

/// Write sites, readers and the merge groups formed so far.
struct Groups {
    np: Val,
    multi: bool,
    defs: Vec<u32>,
    defsites: HashMap<Val, Vec<(usize, usize)>>,
    read0: Vec<u32>,
    /// representative -> the values merged into it
    sources: HashMap<Val, Vec<Val>>,
}

impl Groups {
    fn new(f: &Func) -> Groups {
        let nv = f.val_types.len();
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
        Groups {
            np: f.params.len() as Val,
            multi: std::env::var_os("FIRN_COAL_SINGLE").is_none(),
            defs,
            defsites,
            read0: count_reads(f),
            sources: HashMap::default(),
        }
    }
}
