// SPDX-License-Identifier: MPL-2.0
//! Block liveness (backward dataflow), bitsets and exact call crossings.

use super::*;

pub(crate) struct Live {
    /// linear position of the first instruction per block
    pub(crate) block_start: Vec<usize>,
    /// position of the terminator per block
    pub(crate) block_end: Vec<usize>,
    /// position of every instruction: pos[block][index]
    pub(crate) pos: Vec<Vec<usize>>,
    pub(crate) live_in: Vec<Vec<bool>>,
    pub(crate) live_out: Vec<Vec<bool>>,
    /// Did the data flow reach its fixed point? (round 87 -- the loop has a
    /// round limit, and below that limit the sets may be TOO SMALL. Anything
    /// finer than the interval bounds may then not be derived from them.)
    pub(crate) converged: bool,
}

pub(crate) fn compute_live(f: &Func) -> Live {
    let nb = f.blocks.len();
    let nv = f.val_types.len();
    let mut pos = Vec::with_capacity(nb);
    let mut block_start = vec![0usize; nb];
    let mut block_end = vec![0usize; nb];
    let mut p = 1usize;
    for (bi, b) in f.blocks.iter().enumerate() {
        block_start[bi] = p;
        let mut v = Vec::with_capacity(b.insts.len());
        for _ in &b.insts {
            v.push(p);
            p += 1;
        }
        block_end[bi] = p;
        p += 1;
        pos.push(v);
    }

    let mut usek = vec![vec![false; nv]; nb];
    let mut defk = vec![vec![false; nv]; nb];
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for &u in buf.iter() {
                if (u as usize) < nv && !defk[bi][u as usize] {
                    usek[bi][u as usize] = true;
                }
            }
            if let Some(d) = i.dst {
                if (d as usize) < nv {
                    defk[bi][d as usize] = true;
                }
            }
        }
        let t = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = t {
            if (v as usize) < nv && !defk[bi][v as usize] {
                usek[bi][v as usize] = true;
            }
        }
    }

    let (live_in, live_out, converged) = fixed_point(f, &usek, &defk);
    Live { block_start, block_end, pos, live_in, live_out, converged }
}

/// `live_in` and `live_out` per block, and whether they stopped growing within the round limit.
fn fixed_point(f: &Func, usek: &[Vec<bool>], defk: &[Vec<bool>]) -> (Vec<Vec<bool>>, Vec<Vec<bool>>, bool) {
    let (nb, nv) = (f.blocks.len(), f.val_types.len());
    let preds = crate::mem2reg::preds(f);
    let mut live_in = usek.to_vec();
    let mut live_out = vec![vec![false; nv]; nb];
    // A block has news only after `live_in` of a successor grew: the sets only ever gain values.
    let mut stale = vec![true; nb];
    for _ in 0..nb + 5 {
        let mut settled = true;
        for bi in (0..nb).rev() {
            if !std::mem::take(&mut stale[bi]) {
                continue;
            }
            let mut grew = false;
            for s in f.blocks[bi].term.successors().into_iter().map(|s| s as usize).filter(|s| *s < nb) {
                for v in 0..nv {
                    if live_in[s][v] && !live_out[bi][v] {
                        live_out[bi][v] = true;
                        if !defk[bi][v] && !live_in[bi][v] {
                            live_in[bi][v] = true;
                            grew = true;
                        }
                    }
                }
            }
            if grew {
                settled = false;
                preds[bi].iter().for_each(|p| stale[*p] = true);
            }
        }
        if settled {
            return (live_in, live_out, true);
        }
    }
    // The caller must not draw any conclusion from these sets that is finer than the interval
    // bounds (round 87).
    (live_in, live_out, false)
}

// ------------------------------------------------- exact crossings (r87) ---
//
// ROUND 87 -- WHY THIS EXISTS, and it is the finding of the round.
//
// `crosses_call` used to be asked as "does a call position lie between the
// first and the last touch of the value". That is the INTERVAL, and the
// interval is a straight line through a graph: the blocks are numbered, and
// everything numbered in between counts as "in between" even when no path
// from the definition to the use runs through it at all.
//
// A value that crosses a call may only have one of the five callee-saved
// registers. Every false positive here therefore costs seven of twelve
// registers and pushes the value onto the stack once those five are taken.
//
// This function asks the question exactly: a value crosses the call at `p`
// exactly when it is live BEFORE `p` and live AFTER `p`. That is what
// "survives the call" means, it is the textbook definition of live-through,
// and it follows the control flow instead of the block numbering. An
// argument that dies at the call is live before and dead after -- it does
// not survive it. The result of the call is dead before and live after --
// it does not survive it either.
//
// Sound in the other direction as well: two intervals that both hold `r10`
// still never overlap, because the linear scan keeps using the CLOSED
// interval `[start,end]` for that. This function only ever removes a
// RESTRICTION, it never shortens a lifetime.
//
// The bitsets are words, not `Vec<bool>`: `gctext__gctext_write` has 56,359
// values, and one pass over a `Vec<bool>` per call instruction would have
// cost more than the whole allocation.
pub(super) struct Bits {
    pub(super) w: Vec<u64>,
}

impl Bits {
    pub(super) fn new(n: usize) -> Bits {
        Bits { w: vec![0u64; n / 64 + 1] }
    }
    pub(super) fn from_bools(b: &[bool]) -> Bits {
        let mut s = Bits::new(b.len());
        for (i, &x) in b.iter().enumerate() {
            if x {
                s.w[i >> 6] |= 1u64 << (i & 63);
            }
        }
        s
    }
    pub(super) fn set(&mut self, i: usize) {
        self.w[i >> 6] |= 1u64 << (i & 63);
    }
    pub(super) fn clear(&mut self, i: usize) {
        self.w[i >> 6] &= !(1u64 << (i & 63));
    }
    pub(super) fn get(&self, i: usize) -> bool {
        self.w[i >> 6] & (1u64 << (i & 63)) != 0
    }
    pub(super) fn copy_from(&mut self, o: &Bits) {
        self.w.copy_from_slice(&o.w);
    }
    pub(super) fn fill_from_bools(&mut self, b: &[bool]) {
        for x in self.w.iter_mut() {
            *x = 0;
        }
        for (i, &x) in b.iter().enumerate() {
            if x {
                self.w[i >> 6] |= 1u64 << (i & 63);
            }
        }
    }
    /// `self |= a & b`
    #[allow(dead_code)]
    pub(super) fn or_and(&mut self, a: &Bits, b: &Bits) {
        for i in 0..self.w.len() {
            self.w[i] |= a.w[i] & b.w[i];
        }
    }
}

/// `__cpu_features()` -- ROUND 87, A BUG OF ROUND 82.
///
/// `unsupported_basic` lets three vector instructions through to this
/// allocating path, among them `__cpu_features()`. Its `cpuid` sequence in
/// `simd.rs` writes `r9`, `r10` and `r11` and says so in its own comment:
/// "carry no value ON THE BASE PATH of the code generator". On THIS path
/// they do -- all three are `TEMP_REGS`.
///
/// Found in tests/1613_crypto.fi: `sha256_new` held the address of its
/// `accel` flag in `r9` across the sequence, `xor r9d, r9d` erased it, and
/// the write afterwards went to address 0. The bug is older than this round;
/// the exact crossing question merely made it happen every time instead of
/// depending on the day. Values that survive the sequence therefore count as
/// surviving a call, and only the callee-saved registers remain -- `rbx` is
/// pushed and popped by the sequence itself.
pub(super) fn is_cpuid(op: &Op) -> bool {
    matches!(op, Op::Simd { kind: crate::simd::SimdKind::CpuFeatures, .. })
}

/// Calls `f` for every index that is set in BOTH bitsets. Word by word:
/// `gctext__gctext_write` has 56,359 values, and a pass over a `Vec<bool>`
/// per clobbering instruction would cost more than the whole allocation.
pub(super) fn each_and(a: &Bits, b: &Bits, mut f: impl FnMut(usize)) {
    for (i, (x, y)) in a.w.iter().zip(b.w.iter()).enumerate() {
        let mut m = x & y;
        while m != 0 {
            f(i * 64 + m.trailing_zeros() as usize);
            m &= m - 1;
        }
    }
}

/// For every value: WHICH pool registers really die while it is alive?
/// Exact, along the control flow, using [`inst_clobbers`] as its only table.
pub(super) fn exact_crossings(f: &Func, live: &Live) -> Vec<RegMask> {
    let nv = f.val_types.len();
    let mut killed = vec![0 as RegMask; nv];
    let mut after = Bits::new(nv);
    let mut cur = Bits::new(nv);
    let mut buf = Vec::new();
    let mut pins = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        cur.fill_from_bools(&live.live_out[bi]);
        // The terminator runs AFTER the last instruction and reads its value
        // there; `live_out` is the state after the terminator.
        let tv = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            if (v as usize) < nv {
                cur.set(v as usize);
            }
        }
        for i in b.insts.iter().rev() {
            let m = inst_clobbers(i);
            if m != 0 {
                after.copy_from(&cur);
            }
            if let Some(d) = i.dst {
                if (d as usize) < nv {
                    cur.clear(d as usize);
                }
            }
            buf.clear();
            i.op.uses(&mut buf);
            for &u in buf.iter() {
                if (u as usize) < nv {
                    cur.set(u as usize);
                }
            }
            if m != 0 {
                // Live BEFORE and live AFTER is the textbook definition of
                // live-through: an operand that dies here does not survive
                // the instruction, the result does not exist before it.
                each_and(&cur, &after, |v| killed[v] |= m);
                // THE OTHER HALF, and it cost a segmentation fault to find:
                // "does not survive the instruction" is not the same as "may
                // stand in any register at it". A few instructions fetch
                // their operands into FIXED registers ONE AFTER THE OTHER,
                // and the second fetch overwrites the home of the first.
                //
                //   call rax          the target is loaded LAST, after
                //                     rdi..r9 have been set -- a target
                //                     living in `rdi` is gone by then
                //                     (measured: tests/1402 jumped to 0x10).
                //   syscall           the number goes into rax last, likewise.
                //   rep movsb         rdi, then rsi: a source living in `rdi`
                //                     is overwritten by the destination.
                //   cmov / cmpxchg    rdx is written before the other two
                //                     operands are read.
                //
                // The interval question used to hide all of that: an
                // operand's interval ENDS at the instruction, so it counted
                // as crossing it anyway. The exact question sees it die there
                // and would hand it exactly the register about to be
                // overwritten. So these operands are pinned by hand.
                //
                // Deliberately NOT in the list: the arguments of a normal
                // `call` and of a `syscall`. Those go through
                // `parallel_reg_moves`, which resolves any permutation and
                // breaks cycles over `rax` -- and they are the big group,
                // several thousand values.
                op_pins(&i.op, &mut pins);
                for &pv in pins.iter() {
                    if (pv as usize) < nv {
                        killed[pv as usize] |= m;
                    }
                }
            }
        }
    }
    killed
}

// ---------------------------------------------------------- Cell analysis ---
