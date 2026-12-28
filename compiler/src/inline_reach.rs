// SPDX-License-Identifier: MPL-2.0
//! Tells the size-ordered inliner which callers a tier can skip.
//!
//! The phase runs through all functions once per callee size, and nearly every
//! caller has no call that small. What a caller calls and how big each function
//! is stays known here, so only the callers with a possible site are read.

use crate::fir::Module;
use crate::inline::inlinable;
use crate::inline_graph::CallGraph;

/// A function some caller calls; may be one it no longer does.
struct Callee {
    func: usize,
    /// The caller was read and no call of it can be embedded, now or later:
    /// the reasons (recursion, signature) do not change with the body.
    refused: bool,
}

pub(crate) struct Reach {
    sizes: Vec<usize>,
    can_embed: Vec<bool>,
    calls: Vec<Vec<Callee>>,
}

impl Reach {
    pub fn new(m: &Module, cg: &CallGraph) -> Reach {
        let callees = |list: &Vec<usize>| list.iter().map(|&func| Callee { func, refused: false }).collect();
        Reach {
            sizes: m.funcs.iter().map(|f| f.inst_count()).collect(),
            can_embed: m.funcs.iter().map(inlinable).collect(),
            calls: cg.callees().iter().map(callees).collect(),
        }
    }

    /// Is this callee an embedding of at most `tier` instructions?
    pub fn fits(&self, callee: usize, tier: usize) -> bool {
        self.sizes[callee] <= tier && self.can_embed[callee]
    }

    /// `false`: no call of `caller` can be embedded in this tier.
    pub fn may_have_site(&self, caller: usize, tier: usize) -> bool {
        self.calls[caller].iter().any(|c| !c.refused && c.func != caller && self.fits(c.func, tier))
    }

    /// All of `caller` was read in this tier and it has no site (any more).
    pub fn exhausted(&mut self, caller: usize, tier: usize) {
        let mut list = std::mem::take(&mut self.calls[caller]);
        list.iter_mut().filter(|c| self.fits(c.func, tier)).for_each(|c| c.refused = true);
        self.calls[caller] = list;
    }

    /// `callee` was embedded into `caller`, with the calls it contains.
    pub fn embedded(&mut self, caller: usize, callee: usize) {
        let new = std::mem::take(&mut self.calls[callee]);
        let list = &mut self.calls[caller];
        for c in &new {
            match list.iter_mut().find(|known| known.func == c.func) {
                Some(known) => known.refused = false,
                None => list.push(Callee { func: c.func, refused: false }),
            }
        }
        self.calls[callee] = new;
    }

    /// The body of `caller` is complete again after embeddings.
    pub fn resized(&mut self, m: &Module, caller: usize) {
        self.sizes[caller] = m.funcs[caller].inst_count();
        self.can_embed[caller] = inlinable(&m.funcs[caller]);
    }
}
