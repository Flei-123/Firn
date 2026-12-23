// SPDX-License-Identifier: MPL-2.0
//! Lifetimes of the values: one interval with a weight, and the pieces per block.

use super::*;

pub(super) struct Spans {
    pub(super) start: Vec<usize>,
    pub(super) end: Vec<usize>,
    pub(super) weight: Vec<u64>,
}

impl Spans {
    fn touch(&mut self, v: Val, p: usize, w: u64) {
        let v = v as usize;
        if v >= self.start.len() {
            return;
        }
        self.start[v] = self.start[v].min(p);
        self.end[v] = self.end[v].max(p);
        self.weight[v] = self.weight[v].saturating_add(w);
    }
}

fn read_by_term(term: &Term) -> Option<Val> {
    match term {
        Term::BrCond { cond, .. } => Some(*cond),
        Term::Switch { val, .. } => Some(*val),
        Term::Ret(Some(v)) => Some(*v),
        _ => None,
    }
}

pub(super) fn measure_spans(f: &Func, live: &Live, depth: &[u32]) -> Spans {
    let nv = f.val_types.len();
    let mut spans = Spans { start: vec![usize::MAX; nv], end: vec![0; nv], weight: vec![0; nv] };
    for i in 0..f.params.len() {
        spans.touch(i as Val, 0, 1);
    }
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        let w = 10u64.saturating_pow(depth[bi]);
        for v in 0..nv {
            if live.live_in[bi][v] {
                spans.touch(v as Val, live.block_start[bi], 0);
            }
            if live.live_out[bi][v] {
                spans.touch(v as Val, live.block_end[bi], 0);
            }
        }
        for (ii, i) in b.insts.iter().enumerate() {
            let p = live.pos[bi][ii];
            buf.clear();
            i.op.uses(&mut buf);
            for &u in &buf {
                spans.touch(u, p, w);
            }
            if let Some(d) = i.dst {
                spans.touch(d, p, w);
            }
        }
        if let Some(v) = read_by_term(&b.term) {
            spans.touch(v, live.block_end[bi], w);
        }
    }
    spans
}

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
pub(super) fn live_segments(f: &Func, live: &Live) -> Vec<Vec<(usize, usize)>> {
    let nv = f.val_types.len();
    let mut segs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nv];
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
                if let Some(v) = read_by_term(&b.term) {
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
    segs
}
