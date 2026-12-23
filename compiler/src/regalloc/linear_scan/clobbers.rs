// SPDX-License-Identifier: MPL-2.0
//! What destroys registers, where, and what saving around a call costs.

use super::*;

pub(super) struct Clobbers {
    all: Vec<(usize, RegMask)>,
    without_calls: Vec<(usize, RegMask)>,
    /// (position, weight, block, instruction index)
    pub(super) calls: Vec<(usize, u64, usize, usize)>,
}

fn killed_between(list: &[(usize, RegMask)], sp: usize, ep: usize) -> RegMask {
    list.iter().filter(|&&(p, _)| sp <= p && p <= ep).fold(0, |m, &(_, k)| m | k)
}

impl Clobbers {
    // Where does something get destroyed, and what (round 90). ONE list, from
    // ONE table -- see `inst_clobbers`. The rough answer below sums the masks
    // over the interval, the exact one over the control flow; before round 90
    // these were two lists with two different op sets, and the difference was
    // the bug of this round.
    pub(super) fn new(f: &Func, live: &Live, depth: &[u32]) -> Clobbers {
        let mut c = Clobbers { all: Vec::new(), without_calls: Vec::new(), calls: Vec::new() };
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                let p = live.pos[bi][ii];
                let m = inst_clobbers(i);
                if m != 0 {
                    c.all.push((p, m));
                }
                if matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. }) {
                    c.calls.push((p, 10u64.saturating_pow(depth[bi]), bi, ii));
                } else if m != 0 {
                    c.without_calls.push((p, m));
                }
            }
        }
        c
    }

    // The interval answer: everything destroyed anywhere between the first
    // and the last touch of the value. Always safe, never finer than the
    // control flow.
    pub(super) fn rough(&self, sp: usize, ep: usize) -> RegMask {
        killed_between(&self.all, sp, ep)
    }

    /// Like `rough`, but without the real calls.
    pub(super) fn rough_without_calls(&self, sp: usize, ep: usize) -> RegMask {
        killed_between(&self.without_calls, sp, ep)
    }

    // Cost of the calls that really lie INSIDE (s < p < e): store +
    // restore per run. A call AT the edge is the last reader or
    // the producer and needs nothing.
    pub(super) fn call_cost(&self, sp: usize, ep: usize) -> u64 {
            let mut c: u64 = 0;
            for &(p, w, _, _) in self.calls.iter() {
                if sp < p && p < ep {
                    c = c.saturating_add(w.saturating_mul(2));
                }
            }
            c
    }
}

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
pub(super) struct CallSave {
    pub(super) on: bool,
    pub(super) int: bool,
    pub(super) k: u64,
}

impl CallSave {
    pub(super) fn from_env(f: &Func) -> CallSave {
        let on = std::env::var_os("FIRN_NO_CALLSAVE").is_none()
            && match std::env::var("FIRN_CS_FN") {
                Ok(x) => f.name.contains(&x),
                Err(_) => true,
            };
        CallSave {
            on,
            int: std::env::var_os("FIRN_CS_INT").is_some(),
            k: std::env::var("FIRN_CS_K").ok().and_then(|v| v.parse().ok()).unwrap_or(2),
        }
    }
}
