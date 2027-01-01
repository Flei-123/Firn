// SPDX-License-Identifier: MPL-2.0
//! Handing out the integer registers.

use super::*;

// Four pools, from the most restricted to the freest register. `fits`
// checks whether a register tolerates the crossings of an interval.
pub(super) fn fits(iv: &Iv, r: &str) -> bool {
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

impl Scan<'_> {
    pub(super) fn use_register(&mut self, v: Val, r: &'static str) {
        if CALLEE_SAVED.contains(&r) && !self.used_saved.contains(&r) {
            self.used_saved.push(r);
        }
        self.assign.insert(v, r);
    }

    fn count_lost(&mut self, iv: &Iv) {
        if iv.killed & M_CALL != 0 {
            self.st.lost_call += 1;
        } else {
            self.st.lost_plain += 1;
        }
    }

    /// `density`, but over the pieces the value really occupies.
    fn segment_density(&self, iv: &Iv) -> u64 {
        if std::env::var_os("FIRN_HOLES_SPAN").is_some() {
            return density(iv);
        }
        let l = seg_len(&self.segs[iv.val as usize]).max(1);
        iv.weight.saturating_mul(64) / l
    }

    pub(super) fn meets_any(&self, on: &[Iv], iv: &Iv) -> bool {
        on.iter().any(|a| segs_meet(&self.segs[a.val as usize], &self.segs[iv.val as usize]))
    }

    // ROUND TEMPO 13: the scan with gaps. Instead of a list of active
    // intervals, every register holds the intervals it currently carries
    // (expired ones drop out as soon as the scan is past their end).
    // A register is free for `iv` if it fits (`fits`) and none of
    // its intervals shares a piece with `iv`. The order of the
    // preferences is that of the old scan: first the restricted registers,
    // the callee-saved last.
    pub(super) fn assign_int_with_gaps(&mut self, ivs: &[Iv]) {
        let pref: Vec<&'static str> = TEMP_REGS
            .iter()
            .rev()
            .chain(DIV_SPARE.iter().rev())
            .chain(ARG_SPARE.iter().rev())
            .chain(CALLEE_SAVED.iter().rev())
            .copied()
            .collect();
        let mut on_reg: Vec<Vec<Iv>> = vec![Vec::new(); pref.len()];
        let arg_hint = self.hints_of_groups(argument_hints(self.f, &pref));
        for iv in ivs.iter().copied() {
            for l in on_reg.iter_mut() {
                l.retain(|a| a.end >= iv.start);
            }
            let order = self.register_order(&iv, &pref, arg_hint.get(&iv.val).copied());
            let pick = order.into_iter().find(|&k| fits(&iv, pref[k]) && !self.meets_any(&on_reg[k], &iv));
            if let Some(k) = pick.or_else(|| self.displace(&iv, &pref, &mut on_reg)) {
                self.use_register(iv.val, pref[k]);
                on_reg[k].push(iv);
            } else {
                self.count_lost(&iv);
            }
        }
        self.retry_unplaced(ivs, &pref);
    }

    /// The interval of a merged value belongs to its representative, so the hint goes there.
    fn hints_of_groups(&self, mut hints: HashMap<Val, usize>) -> HashMap<Val, usize> {
        let mut merged: Vec<(Val, Val)> = self.coalesced.iter().map(|(t, p)| (*t, *p)).collect();
        merged.sort_unstable();
        for (t, p) in merged {
            if let Some(&h) = hints.get(&t) {
                hints.entry(p).or_insert(h);
            }
        }
        hints
    }

    fn register_order(&self, iv: &Iv, pref: &[&'static str], hint: Option<usize>) -> Vec<usize> {
        // Whoever is here only because of the save at the call takes a
        // callee-saved register first (TEMPO 12) -- that costs nothing there.
        let order: Vec<usize> = if self.save_set.contains(&iv.val) {
            let mut o: Vec<usize> = (0..pref.len()).filter(|&k| CALLEE_SAVED.contains(&pref[k])).collect();
            o.extend((0..pref.len()).filter(|&k| !CALLEE_SAVED.contains(&pref[k])));
            o
        } else {
            (0..pref.len()).collect()
        };
        match hint {
            Some(h) => std::iter::once(h).chain(order.into_iter().filter(|&k| k != h)).collect(),
            None => order,
        }
    }

    // Displacing: the register whose interfering intervals
    // together are worth the least -- and only if EACH of them is
    // less dense than `iv`.
    fn displace(&mut self, iv: &Iv, pref: &[&'static str], on_reg: &mut [Vec<Iv>]) -> Option<usize> {
        let sv = &self.segs[iv.val as usize];
        let di = self.segment_density(iv);
        let mut best: Option<(usize, u64)> = None;
        for (k, r) in pref.iter().enumerate() {
            if !fits(iv, r) {
                continue;
            }
            let mut sum: u64 = 0;
            let mut ok = true;
            for a in on_reg[k].iter() {
                if segs_meet(&self.segs[a.val as usize], sv) {
                    let da = self.segment_density(a);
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
        let (k, _) = best?;
        let mut keep: Vec<Iv> = Vec::new();
        for a in on_reg[k].drain(..) {
            if segs_meet(&self.segs[a.val as usize], sv) {
                self.assign.remove(&a.val);
                self.st.evicted += 1;
            } else {
                keep.push(a);
            }
        }
        on_reg[k] = keep;
        Some(k)
    }

    pub(super) fn assign_int_whole(&mut self, ivs: &[Iv]) {
        let mut pools = Pools::new();
        let mut active: Vec<(Iv, &'static str)> = Vec::new();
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
                    pools.release(r);
                } else {
                    k += 1;
                }
            }
            if let Some(r) = pools.take(&iv, self.save_set.contains(&iv.val)) {
                self.use_register(iv.val, r);
                active.push((iv, r));
            } else if let Some(w) = least_dense(&active, &iv) {
                let (old, r) = active.remove(w);
                self.assign.remove(&old.val);
                self.assign.insert(iv.val, r);
                active.push((iv, r));
                self.st.evicted += 1;
            } else {
                // this value stays in the stack slot
                self.count_lost(&iv);
            }
        }
    }
}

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
fn least_dense(active: &[(Iv, &'static str)], iv: &Iv) -> Option<usize> {
    let mut worst: Option<usize> = None;
    for (k, (a, r)) in active.iter().enumerate() {
        if !fits(iv, r) {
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
    worst.filter(|&w| density(&active[w].0) < density(iv))
}

struct Pools {
    saved: Vec<&'static str>,
    temp: Vec<&'static str>,
    arg: Vec<&'static str>,
    div: Vec<&'static str>,
}

impl Pools {
    fn new() -> Pools {
        Pools {
            saved: CALLEE_SAVED.to_vec(),
            temp: TEMP_REGS.to_vec(),
            arg: ARG_SPARE.to_vec(),
            div: DIV_SPARE.to_vec(),
        }
    }

    fn release(&mut self, r: &'static str) {
        if TEMP_REGS.contains(&r) {
            self.temp.push(r);
        } else if ARG_SPARE.contains(&r) {
            self.arg.push(r);
        } else if DIV_SPARE.contains(&r) {
            self.div.push(r);
        } else {
            self.saved.push(r);
        }
    }

    // fill the restricted pools first, callee-saved last (it costs
    // prologue/epilogue) — unless the interval crosses a call, in which
    // case only callee-saved ones come into question.
    // `rposition` keeps the old `pop()` preference (the last free
    // register of a pool) wherever the whole pool fits, and skips exactly
    // the registers this interval may not have.
    //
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
    fn take(&mut self, iv: &Iv, saved_first: bool) -> Option<&'static str> {
        let order = if saved_first {
            [&mut self.saved, &mut self.temp, &mut self.div, &mut self.arg]
        } else {
            [&mut self.temp, &mut self.div, &mut self.arg, &mut self.saved]
        };
        for pool in order {
            if let Some(k) = pool.iter().rposition(|r| fits(iv, r)) {
                return Some(pool.remove(k));
            }
        }
        None
    }
}
