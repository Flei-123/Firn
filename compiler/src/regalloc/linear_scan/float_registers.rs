// SPDX-License-Identifier: MPL-2.0
//! Handing out the SSE registers.

use super::*;

// ROUND XMM3: the same pass once more, for the SSE class.
//
// It is simpler than the upper one: all twelve registers are
// equivalent (none is an argument, division or callee-saved
// register), and what crosses a call has already been sorted out above.
impl Scan<'_> {
    pub(super) fn assign_float_with_gaps(&mut self, fp_ivs: &[Iv]) {
        // ROUND TEMPO 13: the same gaps for the SSE class.
        let mut on_fp: Vec<Vec<Iv>> = vec![Vec::new(); FP_POOL.len()];
        for iv in fp_ivs.iter().copied() {
            for l in on_fp.iter_mut() {
                l.retain(|a| a.end >= iv.start);
            }
            let free = (0..FP_POOL.len()).rev().find(|&k| !self.meets_any(&on_fp[k], &iv));
            if let Some(k) = free.or_else(|| self.displace_float(&iv, &mut on_fp)) {
                self.fp_assign.insert(iv.val, FP_POOL[k]);
                on_fp[k].push(iv);
            }
        }
    }

    fn displace_float(&mut self, iv: &Iv, on_fp: &mut [Vec<Iv>]) -> Option<usize> {
        let sv = &self.segs[iv.val as usize];
        let mut best: Option<(usize, u64)> = None;
        for k in (0..FP_POOL.len()).rev() {
            let mut sum: u64 = 0;
            let mut ok = true;
            for a in on_fp[k].iter() {
                if segs_meet(&self.segs[a.val as usize], sv) {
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
        let (k, _) = best?;
        let mut keep: Vec<Iv> = Vec::new();
        for a in on_fp[k].drain(..) {
            if segs_meet(&self.segs[a.val as usize], sv) {
                self.fp_assign.remove(&a.val);
            } else {
                keep.push(a);
            }
        }
        on_fp[k] = keep;
        Some(k)
    }

    pub(super) fn assign_float_whole(&mut self, fp_ivs: &[Iv]) {
        let mut free_fp: Vec<&'static str> = FP_POOL.to_vec();
        let mut active_fp: Vec<(Iv, &'static str)> = Vec::new();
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
                    self.fp_assign.insert(iv.val, r);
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
                            self.fp_assign.remove(&old.val);
                            self.fp_assign.insert(iv.val, r);
                            active_fp.push((iv, r));
                        }
                    }
                }
            }
        }
    }
}
