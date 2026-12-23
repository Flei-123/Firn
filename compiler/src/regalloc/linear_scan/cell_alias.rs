// SPDX-License-Identifier: MPL-2.0
//! Values that live in the register of their cell: load aliases and updates on the spot.

use super::*;

impl Scan<'_> {
    // ---- cell alias (round 40) -----------------------------------------
    // `d = load c` with exactly ONE use in the same block, before which the
    // cell is not written: d needs no place of its own, its value is already
    // in the cell register. The load disappears during emission, the use
    // reads the cell register directly through `loc()` — that strikes three
    // quarters of the `mov r9, r15` copies in front of every use of the
    // loop counter (hottest loop of `decode`: 3 copies per iteration,
    // 33.5 M iterations in the realweb run).
    pub(super) fn alias_cell_loads(&mut self, read: &[u32]) {
        let f = self.f;
        for b in &f.blocks {
            for (ii, inst) in b.insts.iter().enumerate() {
                let (Op::Load { addr }, Some(d)) = (&inst.op, inst.dst) else {
                    continue;
                };
                if let Some(rc) = self.aliased_cell(b, ii, *addr, d, read) {
                    self.alloc.alias.insert(d, rc);
                    self.alloc.alias_src.insert(d, *addr);
                }
            }
        }
    }

    /// The cell register, if every use of `d` may read it directly.
    fn aliased_cell(&self, b: &Block, ii: usize, addr: Val, d: Val, read: &[u32]) -> Option<&'static str> {
        // ROUND XMM3: the alias says "the value is already in the
        // cell register" -- that is an INTEGER register. For a
        // floating-point value that would be a confusion of the register classes.
        if self.f.val_ty(d).is_float() {
            return None;
        }
        // ROUND TEMPO 8: do NOT alias a merged source. The
        // alias omits the load entirely ("the value is already in the
        // cell register") -- the slot with which it was merged
        // would then never get it.
        if self.coalesced.contains_key(&d) || self.coalesced.values().any(|q| *q == d) {
            return None;
        }
        // FULL WIDTH ONLY: at 8/16/32 bits the load pulls the relevant bits
        // out via movzx/mov32 — the cell register contains leftovers in the
        // upper part, and an alias would read them along (round 40, failure
        // picture 211_generic_struct/430_ct_select/416_error_output).
        if b.insts[ii].ty.bits().max(8) != 64 {
            return None;
        }
        let rc = *self.alloc.cells.get(&addr)?;
        let needs = read.get(d as usize).copied().unwrap_or(0) as usize;
        if needs == 0 {
            return None;
        }
        // ALL uses must lie in this block before the cell is written
        // again (with several uses the alias strikes every copy
        // nonetheless, say the counter as index for source AND target
        // in the copy loop of the decoder).
        let mut found = 0usize;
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
        let mut nbuf = Vec::new();
        for nj in b.insts.iter().skip(ii + 1) {
            nbuf.clear();
            nj.op.uses(&mut nbuf);
            found += nbuf.iter().filter(|u| **u == d).count();
            if let Some(d2) = nj.dst {
                if d2 != d && used_register(&self.alloc, d2, rc) {
                    return None;
                }
            }
            // A call destroys all caller-saved registers; the cell
            // value then sits only in the frame, not in the
            // register. (Failure picture: bin/layoutdump.fi crashed
            // in `intern_find` with t=0.)
            if matches!(nj.op, Op::Call { .. } | Op::CallIndirect { .. } | Op::Syscall { .. } | Op::ThreadSpawn { .. })
                && !CALLEE_SAVED.contains(&rc)
            {
                return None;
            }
            if matches!(nj.op, Op::Store { addr: a2, .. } if a2 == addr) {
                break; // after that the value loaded is stale
            }
        }
        if found == needs {
            return Some(rc);
        }
        // A remaining use can sit in the terminator (brcond/ret).
        // Switch NOT: that one expects the value in the frame
        // (codegen_switch).
        let in_term = match &b.term {
            Term::BrCond { cond, .. } if *cond == d => 1,
            Term::Ret(Some(v)) if *v == d => 1,
            _ => 0,
        };
        (found + in_term == needs && in_term > 0).then_some(rc)
    }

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
    pub(super) fn update_cells_in_place(&mut self, read: &[u32]) {
        let f = self.f;
        for b in &f.blocks {
            for (ii, inst) in b.insts.iter().enumerate() {
                let (Op::Bin(BinOp::Add | BinOp::Sub, a, k), Some(v)) = (&inst.op, inst.dst) else {
                    continue;
                };
                if let Some(rc) = self.in_place_register(b, ii, *a, *k, v, read) {
                    self.alloc.locs[v as usize] = Loc::Reg(rc);
                }
            }
        }
    }

    fn in_place_register(&self, b: &Block, ii: usize, a: Val, k: Val, v: Val, read: &[u32]) -> Option<&'static str> {
        let rc = *self.alloc.alias.get(&a)?;
        let cell = *self.alloc.alias_src.get(&a)?;
        if self.alloc.imm(k).is_none()
            || read.get(v as usize).copied().unwrap_or(0) != 1
            || self.f.is_secret(v)
            // ROUND TEMPO 10: merged values already have their slot;
            // a second path that hands it out breaks it.
            || self.coalesced.contains_key(&v)
            || self.coalesced.values().any(|q| *q == v)
        {
            return None;
        }
        let mut nbuf = Vec::new();
        for nj in b.insts.iter().skip(ii + 1) {
            match &nj.op {
                Op::Store { addr: a2, val } if *a2 == cell => {
                    return (*val == v).then_some(rc);
                }
                Op::Load { addr: a2 } if *a2 == cell => return None,
                Op::Call { .. }
                | Op::CallIndirect { .. }
                | Op::Syscall { .. }
                | Op::ThreadSpawn { .. } => return None,
                _ => {}
            }
            // is the use of an alias value of the same cell still
            // outstanding? That one expects the OLD content.
            nbuf.clear();
            nj.op.uses(&mut nbuf);
            if nbuf.iter().any(|u| {
                *u != a && self.alloc.alias_src.get(u) == Some(&cell)
            }) {
                return None;
            }
        }
        None
    }
}
