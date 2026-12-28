// SPDX-License-Identifier: MPL-2.0
//! Tells the size-ordered inliner which callers a tier can skip.
//!
//! The phase runs through all functions once per callee size, and nearly every
//! caller has no call that small. What a caller calls and how big each function
//! is stays known here, so only the callers with a possible site are read.

use crate::fir::Module;
use crate::inline::{inlinable, CallGraph};

pub(crate) struct Reach {
    sizes: Vec<usize>,
    can_embed: Vec<bool>,
    /// what each function calls; may name one it no longer does
    calls: Vec<Vec<usize>>,
}

impl Reach {
    pub fn new(m: &Module, cg: &CallGraph) -> Reach {
        Reach {
            sizes: m.funcs.iter().map(|f| f.inst_count()).collect(),
            can_embed: m.funcs.iter().map(inlinable).collect(),
            calls: cg.callees().to_vec(),
        }
    }

    /// Is this callee an embedding of at most `tier` instructions?
    pub fn fits(&self, callee: usize, tier: usize) -> bool {
        self.sizes[callee] <= tier && self.can_embed[callee]
    }

    /// `false`: no call of `caller` can be embedded in this tier.
    pub fn may_have_site(&self, caller: usize, tier: usize) -> bool {
        self.calls[caller].iter().any(|&g| g != caller && self.fits(g, tier))
    }

    /// `callee` was embedded into `caller`.
    pub fn embedded(&mut self, m: &Module, caller: usize, callee: usize) {
        let new = std::mem::take(&mut self.calls[callee]);
        for g in &new {
            if !self.calls[caller].contains(g) {
                self.calls[caller].push(*g);
            }
        }
        self.calls[callee] = new;
        self.sizes[caller] = m.funcs[caller].inst_count();
        self.can_embed[caller] = inlinable(&m.funcs[caller]);
    }
}
