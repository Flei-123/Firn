// SPDX-License-Identifier: MPL-2.0
//! The intervals that compete for registers, collected per register class.

use super::*;

impl Scan<'_> {
    pub(super) fn int_intervals(&mut self) -> Vec<Iv> {
        let f = self.f;
        let mut ivs: Vec<Iv> = Vec::new();
        let mut constants = wide_constants(f, &self.alloc.imms);
        // a merged constant stands for a group that is written elsewhere too
        for p in self.coalesced.values() {
            constants.remove(p);
        }
        for v in 0..self.nv {
            if self.spans.start[v] == usize::MAX {
                self.st.no_interval += 1;
                continue;
            }
            if f.is_secret(v as Val) {
                self.st.secret += 1;
                continue; // secret values stay at the stack slot (SPEC §9.2)
            }
            if self.cells.contains_key(&(v as Val)) {
                continue; // is treated as a cell
            }
            if sse_class(f.val_ty(v as Val)) {
                continue; // ROUND XMM3: a class of its own, its own pass below
            }
            if self.alloc.imms.contains_key(&(v as Val)) || self.alloc.frame_addr.contains_key(&(v as Val)) {
                continue; // needs no place at all
            }
            // Values whose place IS the memory (alloca addresses) may get a
            // register; their content keeps lying in the frame.
            let (s, e) = (self.spans.start[v], self.spans.end[v]);
            // The exact answer where it exists, the interval answer otherwise.
            // Both are safe; the exact one is only narrower.
            let mut killed = match &self.exact {
                Some(x) => x[v],
                None => self.clob.rough(s, e),
            };
            if self.callsave.on && self.callsave.int && killed & M_CALL != 0 {
                let c = self.clob.call_cost(s, e);
                if c.saturating_mul(self.callsave.k) < self.spans.weight[v] {
                    killed = self.clob.rough_without_calls(s, e) | (killed & !M_CALL);
                    // What does not come from a call stays: `rough_without_calls`
                    // covers div/rep/select etc., the exact result without
                    // the call bits what the control-flow analysis knew.
                    self.save_set.insert(v as Val);
                }
            }
            if self.want_stats {
                self.st.ivs += 1;
                if self.clob.rough(s, e) & M_CALL != 0 {
                    self.st.cross_call += 1;
                }
                if killed & M_CALL != 0 {
                    self.st.cross_call_exact += 1;
                }
            }
            let mut weight = self.spans.weight[v];
            if constants.contains(&(v as Val)) {
                weight = constant_weight(weight);
            }
            ivs.push(Iv { val: v as Val, start: s, end: e, weight, killed, is_cell: false });
        }
        self.add_int_cells(&mut ivs);
        ivs.sort_by_key(|i| (i.start, i.end, i.val));
        ivs
    }

    fn add_int_cells(&mut self, ivs: &mut Vec<Iv>) {
        for (&c, _) in self.cells.iter() {
            if self.fp_cells.contains(&c) {
                continue; // belongs to the SSE class (`float_intervals`)
            }
            let cv = c as usize;
            if self.spans.start[cv] == usize::MAX {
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
            let e = self.spans.end[cv];
            let killed = self.clob.rough(s, e);
            // Cells are almost always the hottest values: double the self.spans.weight.
            // (Round 87: they are counted apart. A cell has to survive from the
            // start of the function to its last access, so `crosses_call` is
            // almost always true for it and always CORRECTLY so -- counting it
            // in with the value intervals would make the false-positive rate
            // look better than it is.)
            self.st.cell_ivs += 1;
            if self.holes {
                self.segs[cv] = vec![(s, e)];
            }
            ivs.push(Iv {
                val: c,
                start: s,
                end: e,
                weight: self.spans.weight[cv].saturating_mul(2).max(1),
                killed,
                is_cell: true,
            });
        }
    }

    // ROUND XMM3 -- the floating-point values, collected separately. `fp_taugt`
    // says which come into question at all: a value only gets an
    // `xmm` if EVERY place that defines or reads it stands in the floating-point path
    // of the output. Everything else stays in its slot and is read
    // as before -- so no path in the generator can accidentally treat an
    // `xmm` as an integer register.
    pub(super) fn float_intervals(&mut self) -> Vec<Iv> {
        let f = self.f;
        let mut fp_ivs: Vec<Iv> = Vec::new();
        for v in 0..self.nv {
            if !sse_class(f.val_ty(v as Val)) || !self.fp_ok[v] {
                continue;
            }
            if self.fconst.contains_key(&(v as Val)) {
                continue; // lives in `.rodata`, needs no register (fpool.rs)
            }
            if self.spans.start[v] == usize::MAX || f.is_secret(v as Val) {
                continue;
            }
            if self.cells.contains_key(&(v as Val)) || self.alloc.imms.contains_key(&(v as Val)) {
                continue;
            }
            let (sp, ep) = (self.spans.start[v], self.spans.end[v]);
            let killed = match &self.exact {
                Some(x) => x[v],
                None => self.clob.rough(sp, ep),
            };
            // A call destroys every SSE register: then the slot stays --
            // unless storing at the call is cheaper (ROUND TEMPO 12).
            if destroys_xmm(killed) {
                if !(self.callsave.on && self.clob.call_cost(sp, ep).saturating_mul(self.callsave.k) < self.spans.weight[v]) {
                    continue;
                }
                self.save_set.insert(v as Val);
            }
            fp_ivs.push(Iv { val: v as Val, start: sp, end: ep, weight: self.spans.weight[v], killed: 0, is_cell: false });
        }
        self.add_float_cells(&mut fp_ivs);
        fp_ivs.sort_by_key(|i| (i.start, i.end, i.val));
        // For debugging: FIRN_NO_FP_RA=1 leaves the floating-point values in their
        // slots, the rest of the path stays as it is.
        if std::env::var_os("FIRN_NO_FP_RA").is_some() {
            fp_ivs.clear();
        }
        fp_ivs
    }

    // The floating-point CELLS: as above with the integer cells from the beginning of the
    // function to the last access (their content survives blocks without
    // access), double weight. All sixteen `xmm` are caller-saved --
    // if the lifetime crosses a call, the cell stays in the frame.
    fn add_float_cells(&mut self, fp_ivs: &mut Vec<Iv>) {
        for &c in self.fp_cells.iter() {
            let cv = c as usize;
            if self.spans.start[cv] == usize::MAX {
                continue;
            }
            let e_end = self.spans.end[cv];
            if destroys_xmm(self.clob.rough(0, e_end)) {
                continue;
            }
            if self.holes {
                self.segs[cv] = vec![(0, e_end)];
            }
            fp_ivs.push(Iv {
                val: c,
                start: 0,
                end: e_end,
                weight: self.spans.weight[cv].saturating_mul(2).max(1),
                killed: 0,
                is_cell: true,
            });
        }
    }

    // ROUND 87: the real register pressure. NOT `active.len()` -- `active`
    // only holds the intervals that got a register, so it can never exceed
    // twelve and would report "pressure 12" for a function that needs 900.
    // This is a sweep over the interval ends: how many intervals overlap at
    // the worst position of the function.
    pub(super) fn measure_pressure(&mut self, ivs: &[Iv]) {
        let mut ev: Vec<(usize, i32)> = Vec::with_capacity(ivs.len() * 2);
        for i in ivs.iter() {
            if self.holes && !self.segs[i.val as usize].is_empty() {
                for &(a, z) in self.segs[i.val as usize].iter() {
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
            if cur as usize > self.st.max_live {
                self.st.max_live = cur as usize;
            }
        }
    }
}
