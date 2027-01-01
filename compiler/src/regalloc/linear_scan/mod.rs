// SPDX-License-Identifier: MPL-2.0
//! The linear scan allocator itself (`allocate`): the order of the phases.

use super::*;

mod call_saves;
mod candidates;
mod cell_alias;
mod clobbers;
mod coalesce;
mod float_places;
mod float_registers;
mod int_registers;
mod remat;
mod second_chance;
mod spans;
#[cfg(test)]
mod tests;

use clobbers::*;
use float_places::*;
use remat::*;
use spans::*;

/// What the phases of one allocation share.
struct Scan<'a> {
    f: &'a Func,
    nv: usize,
    live: Live,
    alloc: Alloc,
    st: RaStats,
    want_stats: bool,
    exact: Option<Vec<RegMask>>,
    cells: HashMap<Val, FTy>,
    fconst: HashMap<Val, (String, bool)>,
    fp_ok: Vec<bool>,
    fp_cells: crate::fx::HashSet<Val>,
    clob: Clobbers,
    callsave: CallSave,
    /// values that cross a call and are saved there
    save_set: crate::fx::HashSet<Val>,
    spans: Spans,
    /// the lifetimes are known in pieces (`segs`), not only as one interval
    holes: bool,
    segs: Vec<Vec<(usize, usize)>>,
    /// merged value -> the value whose place it shares
    coalesced: HashMap<Val, Val>,
    assign: HashMap<Val, &'static str>,
    used_saved: Vec<&'static str>,
    fp_assign: HashMap<Val, &'static str>,
}

pub fn allocate(f: &Func) -> Alloc {
    let alloc = all_on_the_stack(f);
    // Safety net against an explosion of memory/time on huge functions:
    // then it stays with the (correct) stack model.
    if f.blocks.is_empty() || f.val_types.is_empty() || f.val_types.len().saturating_mul(f.blocks.len()) > 8_000_000 {
        return alloc;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return alloc;
    }
    let mut scan = Scan::new(f, alloc);
    scan.coalesce_copies();
    let ivs = scan.int_intervals();
    let fp_ivs = scan.float_intervals();
    if scan.want_stats {
        scan.measure_pressure(&ivs);
    }
    scan.assign_registers(&ivs, &fp_ivs);
    scan.finish()
}

fn all_on_the_stack(f: &Func) -> Alloc {
    let nv = f.val_types.len();
    let mut locs: Vec<Loc> = Vec::with_capacity(nv);
    let (frame, _) = layout(f, 0);
    for v in 0..nv {
        locs.push(Loc::Slot(frame.slot.get(v).copied().unwrap_or(0)));
    }
    Alloc {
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
    }
}

impl<'a> Scan<'a> {
    fn new(f: &'a Func, mut alloc: Alloc) -> Scan<'a> {
        let live = compute_live(f);
        // ROUND 87, STAGE 2 -- the exact crossings are no longer just a
        // measurement, they are the answer the allocator works with.
        //
        // Only when the data flow reached its fixed point: below the round limit
        // of `compute_live` the live sets may be TOO SMALL, and a value that is
        // wrongly thought not to survive a call would get `r10` and be destroyed
        // by that call. Then the conservative interval question stands again,
        // exactly as before this round. `FIRN_RA_ROUGH=1` forces that state for
        // troubleshooting.
        let exact = if live.converged && std::env::var_os("FIRN_RA_ROUGH").is_none() {
            Some(exact_crossings(f, &live))
        } else {
            None
        };
        let depth = loop_depth(f);
        let cells = promotable_cells(f);
        let fp_ok = fp_taugt(f);
        let fconst = pool_constants(f, &fp_ok);
        let fp_cells = float_cells(f, &cells, &fp_ok);
        alloc.imms = immediate_consts(f);
        alloc.frame_addr = direct_frame_addrs(f, &alloc.frame);
        for v in alloc.imms.keys() {
            alloc.locs[*v as usize] = Loc::Slot(0);
        }
        // Pieces only with a fixed point of the liveness (otherwise the sets could
        // be too small, the same caution as with `exact_crossings`).
        let holes = live.converged && std::env::var_os("FIRN_NO_HOLES").is_none();
        Scan {
            f,
            nv: f.val_types.len(),
            alloc,
            st: RaStats::default(),
            // ROUND 87: the cause distribution, only when it is asked for.
            want_stats: std::env::var_os("FIRN_RA_STATS").is_some(),
            exact,
            cells,
            fconst,
            fp_ok,
            fp_cells,
            clob: Clobbers::new(f, &live, &depth),
            callsave: CallSave::from_env(f),
            save_set: Default::default(),
            spans: measure_spans(f, &live, &depth),
            holes,
            segs: if holes { live_segments(f, &live) } else { vec![Vec::new(); f.val_types.len()] },
            coalesced: HashMap::default(),
            assign: HashMap::default(),
            used_saved: Vec::new(),
            fp_assign: HashMap::default(),
            live,
        }
    }

    fn assign_registers(&mut self, ivs: &[Iv], fp_ivs: &[Iv]) {
        if !self.holes {
            self.assign_int_whole(ivs);
            self.assign_float_whole(fp_ivs);
            return;
        }
        // Safety net: an interval without pieces would collide with NOBODY
        // and share its register with everyone. Then the whole
        // interval counts in one piece.
        for iv in ivs.iter().chain(fp_ivs.iter()) {
            if self.segs[iv.val as usize].is_empty() {
                self.segs[iv.val as usize] = vec![(iv.start, iv.end)];
            }
        }
        self.assign_int_with_gaps(ivs);
        self.assign_float_with_gaps(fp_ivs);
    }

    fn finish(mut self) -> Alloc {
        let f = self.f;
        if self.want_stats {
            self.st.cells_lost += self.cells.keys().filter(|c| !self.assign.contains_key(c)).count();
        }
        self.enter_registers();
        self.alloc.fconst = std::mem::take(&mut self.fconst);
        let read = count_reads(f);
        if std::env::var("FIRN_NO_ALIAS").is_err() {
            self.alias_cell_loads(&read);
        }
        if std::env::var("FIRN_NO_INPLACE").is_err() {
            self.update_cells_in_place(&read);
        }
        self.enter_merges();

        // Frame including save slots for the callee-saved registers in use
        self.used_saved.sort_unstable();
        let (frame, slots) = layout(f, self.used_saved.len() as u64);
        self.alloc.frame = frame;
        self.alloc.saved = self.used_saved.iter().copied().zip(slots.iter().map(|(_, o)| *o)).collect();
        let save_owner = self.plan_call_saves();
        // ROUND TK2: the value slots by lifetime. Only when the liveness reached
        // its fixed point (below the round limit its sets may be too small).
        if self.live.converged && ra_compact_enabled() {
            compact_frame(f, &mut self.alloc, &self.live, &self.used_saved, &save_owner);
        }
        if self.want_stats {
            self.alloc.stats = Some(self.st);
        }
        self.alloc
    }

    fn enter_registers(&mut self) {
        for (v, r) in self.fp_assign.iter().chain(self.assign.iter()) {
            match self.cells.get(v) {
                Some(t) => {
                    self.alloc.cells.insert(*v, r);
                    self.alloc.cell_ty.insert(*v, *t);
                }
                None => self.alloc.locs[*v as usize] = Loc::Reg(r),
            }
        }
    }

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
    fn enter_merges(&mut self) {
        for (t, ptgt) in self.coalesced.iter() {
            match self.alloc.loc(*ptgt) {
                Loc::Reg(r) => self.alloc.locs[*t as usize] = Loc::Reg(r),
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
                    if !sse_class(self.f.val_ty(*t)) {
                        self.alloc.locs[*t as usize] = Loc::Slot(off);
                    }
                }
            }
        }
    }
}
