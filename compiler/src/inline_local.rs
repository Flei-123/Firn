// SPDX-License-Identifier: MPL-2.0
//! The size inliner. What a function embeds depends on its own body and on the
//! bodies it reaches, never on module order or on a budget shared with other
//! functions: a build after an edit reaches the same code as a fresh one, and
//! the callers can be worked on in parallel.

use crate::fir::{FTy, Func, Module, Op};
use crate::fx::HashMap;
use crate::inline::{forward_only, hot_after_embed, inlinable, loop_blocks, MAX_CALLER_INSTS, REC_CALLER_TIER};
use crate::inline_graph::CallGraph;
use crate::inline_session::Session;
use std::sync::Mutex;

/// Instructions one caller may copy in: `max(floor, own size * percent)`.
/// Bodies marked `#[inline]` are outside of it.
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    pub floor: usize,
    pub percent: usize,
    /// Extra allowance that only call sites inside a loop may use.
    pub loop_extra: usize,
}

/// Which call sites a round takes.
#[derive(Clone, Copy)]
pub(crate) enum Policy {
    /// Small bodies, smallest first, as far as the budget goes.
    Size { budget: Budget, recursive_callers: bool },
    /// Only what carries `#[inline]`.
    Requested,
    /// Bodies without any call, at call sites inside a loop, up to
    /// `allowance` instructions per caller.
    HotLeaves { allowance: usize },
}

impl Policy {
    fn takes(self, body: &Func) -> bool {
        let leaf = || {
            !body.blocks.iter().flat_map(|b| &b.insts).any(|i| {
                matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. } | Op::Syscall { .. })
            })
        };
        inlinable(body)
            && match self {
                Policy::Size { .. } => true,
                Policy::Requested => body.inline_hint == Some(true),
                Policy::HotLeaves { .. } => leaf(),
            }
    }
}

struct Program {
    idx: HashMap<String, usize>,
    cg: CallGraph,
    /// The bodies this round may embed, as they were before it.
    bodies: Vec<Option<Func>>,
    policy: Policy,
    kept: Mutex<HashMap<String, Func>>,
    small: Mutex<HashMap<String, Func>>,
}

#[derive(Clone, Copy)]
struct Site {
    at: usize,
    ii: usize,
    callee: usize,
    size: usize,
    requested: bool,
    in_loop: bool,
}

impl Site {
    /// Requested bodies first, then the smallest, a site in a loop among equals.
    fn rank(&self) -> (bool, usize, bool) {
        (!self.requested, self.size, !self.in_loop)
    }
}

/// How far one caller has got.
struct Progress {
    /// Its size when the round began.
    own: usize,
    copied: usize,
    sites: usize,
}

impl Program {
    /// The callee of the call at `inst`, if this round may embed it there.
    fn callee(&self, ci: usize, inst: &crate::fir::Inst) -> Option<(usize, &Func)> {
        let Op::Call { name, args } = &inst.op else { return None };
        let gi = *self.idx.get(name)?;
        let body = self.bodies[gi].as_ref()?;
        let fits = gi != ci
            && body.params.len() == args.len()
            && !(inst.dst.is_some() && body.ret == FTy::Void)
            && !self.cg.calls_back(gi, ci)
            && !self.cg.self_recursive(gi);
        fits.then_some((gi, body))
    }

    fn allowed(&self, ci: usize, site: &Site, caller_insts: usize, done: &Progress) -> bool {
        if site.requested {
            return true;
        }
        if caller_insts > MAX_CALLER_INSTS {
            return false;
        }
        match self.policy {
            Policy::Size { budget, recursive_callers } => {
                let base = budget.floor.max(done.own * budget.percent / 100);
                let limit = base + if site.in_loop { budget.loop_extra } else { 0 };
                (recursive_callers || !self.cg.self_recursive(ci)) && done.copied + site.size <= limit
            }
            Policy::Requested => false,
            Policy::HotLeaves { allowance } => site.in_loop && done.copied + site.size <= allowance,
        }
    }

    /// The next site of `f` to embed.
    fn next(&self, ci: usize, f: &Func, session: &Session, hot: &[bool], done: &Progress) -> Option<Site> {
        let mut best: Option<Site> = None;
        for (at, &block) in session.order().iter().enumerate() {
            let in_loop = hot.get(at).copied().unwrap_or(false);
            for (ii, inst) in f.blocks[block as usize].insts.iter().enumerate() {
                let Some((callee, body)) = self.callee(ci, inst) else { continue };
                let size = body.inst_count().max(1);
                let requested = body.inline_hint == Some(true);
                let site = Site { at, ii, callee, size, requested, in_loop };
                let cold = !requested && crate::pgo::weights::site_scale(1.0, inst.loc) == 0.0;
                let better = best.is_none_or(|b| site.rank() < b.rank());
                if better && !cold && self.allowed(ci, &site, session.insts(), done) {
                    best = Some(site);
                }
            }
        }
        best
    }

    /// Embeds into one caller and returns the number of embeddings.
    fn grow(&self, ci: usize, f: &mut Func) -> usize {
        let has_site = f.blocks.iter().flat_map(|b| &b.insts).any(|i| self.callee(ci, i).is_some());
        if !has_site || f.constant_time || !f.secret.is_empty() {
            return 0;
        }
        let Some(mut session) = Session::open(f) else { return 0 };
        let keeps_original = matches!(self.policy, Policy::Size { .. }) && self.cg.self_recursive(ci);
        let (mut original, mut middle) = (None, None);
        let mut hot = loop_blocks(f);
        let mut done = Progress { own: session.insts(), copied: 0, sites: 0 };
        while let Some(site) = self.next(ci, f, &session, &hot, &done) {
            if keeps_original && !site.requested {
                if original.is_none() {
                    original = Some(session.snapshot(f));
                }
                if middle.is_none() && site.size > REC_CALLER_TIER {
                    middle = Some(session.snapshot(f));
                }
            }
            let body = self.bodies[site.callee].as_ref().expect("a site has a body");
            let added = session.embed(f, body, site.at, site.ii);
            // The blocks of the body and the continuation are on the loop of the call.
            if forward_only(body) && added == body.blocks.len() + 1 {
                hot = hot_after_embed(&hot, site.at, added);
            } else {
                let on = loop_blocks(f);
                hot = session.order().iter().map(|&b| on[b as usize]).collect();
            }
            done.copied += if site.requested { 0 } else { site.size };
            done.sites += 1;
        }
        session.close(f);
        if let Some(original) = original {
            let middle = middle.unwrap_or_else(|| f.clone());
            self.small.lock().expect("lock").insert(f.name.clone(), middle);
            self.kept.lock().expect("lock").insert(f.name.clone(), original);
        }
        done.sites
    }
}

/// One round over every caller; returns the embeddings and the changed callers.
pub(crate) fn run(m: &mut Module, policy: Policy) -> (usize, Vec<usize>) {
    let idx: HashMap<String, usize> = m.funcs.iter().enumerate().map(|(i, f)| (f.name.clone(), i)).collect();
    let cg = CallGraph::new(m, &idx);
    let bodies = crate::parfn::map_slice(&m.funcs, |f| policy.takes(f).then(|| f.clone()));
    let program = Program { idx, cg, bodies, policy, kept: Default::default(), small: Default::default() };
    let callers: Vec<Mutex<(&mut Func, usize)>> = m.funcs.iter_mut().map(|f| Mutex::new((f, 0))).collect();
    let numbers: Vec<usize> = (0..callers.len()).collect();
    let counts = crate::parfn::map_slice(&numbers, |&ci| {
        let mut caller = callers[ci].lock().expect("lock");
        caller.1 = program.grow(ci, caller.0);
        caller.1
    });
    let changed = numbers.into_iter().filter(|&i| counts[i] > 0).collect();
    crate::inline::rec_originals_put(program.kept.into_inner().expect("lock"));
    crate::inline::rec_small_put(program.small.into_inner().expect("lock"));
    (counts.iter().sum(), changed)
}

#[cfg(test)]
#[path = "inline_local_tests.rs"]
mod tests;
