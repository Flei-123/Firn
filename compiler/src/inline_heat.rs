// SPDX-License-Identifier: MPL-2.0
//! Heat-ordered continuation of the size-ordered inliner phase (`inline_by_size`).
//!
//! When the growth guard of the size phase stops it inside a tier, the remaining
//! budget is not spent by callee size alone: every call site gets an estimated
//! execution count (loop sites weigh `LOOP_WEIGHT`, a callee inherits the counts of
//! its callers through the call graph) and the sites with the best count per copied
//! instruction are embedded until the extra budget is used up.

use crate::fir::{FTy, Func, Module, Op};
use crate::fx::HashMap;
use crate::inline::{forward_only, hot_after_embed, inlinable, loop_blocks, CallGraph};
use crate::inline_session::Session;

const LOOP_WEIGHT: f64 = 8.0;
const HEAT_ROUNDS: usize = 6;
const HEAT_CAP: f64 = 1e12;
const MAX_CALLER_INSTS: usize = 24000;

pub(crate) struct HeatContext<'a> {
    pub idx: &'a HashMap<String, usize>,
    pub cg: &'a mut CallGraph,
    pub self_rec: &'a mut Vec<Option<bool>>,
    pub kept: &'a mut HashMap<String, Func>,
    pub rec_mode: usize,
    pub max_sites: usize,
    pub max_copied: usize,
}

pub(crate) struct HeatResult {
    pub sites: usize,
    pub copied: usize,
    pub threshold: f64,
}

fn site_weight(hot: &[bool], bi: usize) -> f64 {
    if hot.get(bi).copied().unwrap_or(false) {
        LOOP_WEIGHT
    } else {
        1.0
    }
}

fn call_target(m: &Module, idx: &HashMap<String, usize>, ci: usize, inst: &crate::fir::Inst) -> Option<usize> {
    let (name, args) = match &inst.op {
        Op::Call { name, args } => (name, args),
        _ => return None,
    };
    let gi = *idx.get(name)?;
    if gi == ci {
        return None;
    }
    let callee = &m.funcs[gi];
    if !inlinable(callee) || callee.params.len() != args.len() {
        return None;
    }
    if inst.dst.is_some() && callee.ret == FTy::Void {
        return None;
    }
    Some(gi)
}

fn eligible_caller(f: &Func) -> bool {
    !f.constant_time
        && f.secret.is_empty()
        && f.inst_count() <= MAX_CALLER_INSTS
        && f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i)
}

fn function_heat(m: &Module, idx: &HashMap<String, usize>, hot: &[Vec<bool>]) -> Vec<f64> {
    let nf = m.funcs.len();
    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    for (ci, f) in m.funcs.iter().enumerate() {
        for (bi, b) in f.blocks.iter().enumerate() {
            let w = site_weight(&hot[ci], bi);
            for inst in &b.insts {
                if let Op::Call { name, .. } = &inst.op {
                    if let Some(&gi) = idx.get(name) {
                        edges.push((ci, gi, crate::pgo::weights::site_scale(w, inst.loc)));
                    }
                }
            }
        }
    }
    let mut heat = vec![1.0f64; nf];
    for _ in 0..HEAT_ROUNDS {
        let mut next = vec![1.0f64; nf];
        for &(f, g, w) in &edges {
            next[g] = (next[g] + w * heat[f]).min(HEAT_CAP);
        }
        heat = next;
    }
    heat
}

fn score_threshold(m: &Module, idx: &HashMap<String, usize>, hot: &[Vec<bool>], heat: &[f64], max_copied: usize) -> f64 {
    let mut cands: Vec<(f64, usize)> = Vec::new();
    for (ci, f) in m.funcs.iter().enumerate() {
        if !eligible_caller(f) {
            continue;
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            let w = site_weight(&hot[ci], bi);
            for inst in &b.insts {
                if let Some(gi) = call_target(m, idx, ci, inst) {
                    let w = crate::pgo::weights::site_scale(w, inst.loc);
                    if w == 0.0 {
                        continue;
                    }
                    let cost = m.funcs[gi].inst_count().max(1);
                    cands.push((heat[ci] * w / cost as f64, cost));
                }
            }
        }
    }
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut used = 0usize;
    for &(score, cost) in &cands {
        used += cost;
        if used > max_copied {
            return score;
        }
    }
    0.0
}

pub(crate) fn run(m: &mut Module, ctx: &mut HeatContext, changed: &mut Vec<usize>) -> HeatResult {
    let nf = m.funcs.len();
    let verify = std::env::var_os("FIRN_HEAT_VERIFY").is_some();
    let mut hot: Vec<Vec<bool>> = crate::parfn::map_slice(&m.funcs, |f| {
        let has_call = f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i.op, Op::Call { .. })));
        if has_call && f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i) {
            loop_blocks(f)
        } else {
            Vec::new()
        }
    });
    let heat = function_heat(m, ctx.idx, &hot);
    let threshold = score_threshold(m, ctx.idx, &hot, &heat, ctx.max_copied);
    let mut sites = 0usize;
    let mut copied = 0usize;
    for ci in 0..nf {
        if !eligible_caller(&m.funcs[ci]) {
            continue;
        }
        let caller_rec = ctx.is_self_recursive(ci);
        if caller_rec && ctx.rec_mode < 2 {
            continue;
        }
        // Positions, not block numbers: see `Session`. `hot` goes by position too.
        let mut start = 0usize;
        let Some(mut session) = Session::open(&m.funcs[ci]) else { continue };
        while sites < ctx.max_sites && copied < ctx.max_copied && session.insts() <= MAX_CALLER_INSTS {
            let limit = Limit { heat: heat[ci], threshold };
            let Some((at, ii, gi)) = next_site(m, ctx, ci, &session, start, &hot[ci], limit) else { break };
            copied += m.funcs[gi].inst_count();
            if caller_rec && !ctx.kept.contains_key(&m.funcs[ci].name) {
                ctx.kept.insert(m.funcs[ci].name.clone(), m.funcs[ci].clone());
            }
            let callee_blocks = m.funcs[gi].blocks.len();
            let incremental = forward_only(&m.funcs[gi]) && hot[ci].len() == session.order().len();
            let added = session.embed(m, ci, at, ii, gi);
            changed.push(ci);
            sites += 1;
            start = at;
            let by_position = |f: &Func| {
                let on = loop_blocks(f);
                session.order().iter().map(|&b| on[b as usize]).collect::<Vec<bool>>()
            };
            if incremental && added == callee_blocks + 1 {
                hot[ci] = hot_after_embed(&hot[ci], at, added);
                if verify {
                    assert!(hot[ci] == by_position(&m.funcs[ci]), "incremental hot mismatch in {}", m.funcs[ci].name);
                }
            } else {
                hot[ci] = by_position(&m.funcs[ci]);
            }
        }
        session.close(&mut m.funcs[ci]);
        if sites >= ctx.max_sites || copied >= ctx.max_copied {
            break;
        }
    }
    HeatResult { sites, copied, threshold }
}

/// What a site must be worth.
struct Limit {
    /// of the caller
    heat: f64,
    threshold: f64,
}

/// The next site from position `start` on: (position, instruction, callee).
fn next_site(
    m: &Module,
    ctx: &mut HeatContext,
    ci: usize,
    session: &Session,
    start: usize,
    hot: &[bool],
    limit: Limit,
) -> Option<(usize, usize, usize)> {
    for (at, &bi) in session.order().iter().enumerate().skip(start) {
        let w = site_weight(hot, at);
        for (ii, inst) in m.funcs[ci].blocks[bi as usize].insts.iter().enumerate() {
            let Some(gi) = call_target(m, ctx.idx, ci, inst) else { continue };
            let w = crate::pgo::weights::site_scale(w, inst.loc);
            let cost = m.funcs[gi].inst_count().max(1);
            if w == 0.0 || limit.heat * w / (cost as f64) < limit.threshold || ctx.cg.reaches(gi, ci) {
                continue;
            }
            if !ctx.is_self_recursive(gi) {
                return Some((at, ii, gi));
            }
        }
    }
    None
}

impl HeatContext<'_> {
    fn is_self_recursive(&mut self, func: usize) -> bool {
        if let Some(known) = self.self_rec[func] {
            return known;
        }
        let answer = self.cg.self_recursive(func);
        self.self_rec[func] = Some(answer);
        answer
    }
}
