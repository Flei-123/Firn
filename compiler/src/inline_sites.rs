// SPDX-License-Identifier: MPL-2.0
//! Positions of an inlined body: every copied instruction remembers the chain
//! of calls it came through, so a panic can still name each frame.

use crate::fir::{InlinedAt, Loc};

/// Translates the positions of one embedded callee into the caller's table.
pub(crate) struct Embedding<'a> {
    caller_sites: &'a mut Vec<InlinedAt>,
    callee_sites: &'a [InlinedAt],
    /// Caller index (1 based) of the embedded call itself.
    root: u32,
    /// Caller index per callee index, 0 = not translated yet.
    memo: Vec<u32>,
}

impl<'a> Embedding<'a> {
    pub(crate) fn new(caller_sites: &'a mut Vec<InlinedAt>, callee: &str, callee_sites: &'a [InlinedAt], call: Loc) -> Self {
        caller_sites.push(InlinedAt { func: callee.to_string(), call });
        let root = caller_sites.len() as u32;
        Embedding { caller_sites, callee_sites, root, memo: vec![0; callee_sites.len()] }
    }

    /// The caller's version of a position of the callee. "No position" stays so.
    pub(crate) fn loc(&mut self, l: Loc) -> Loc {
        if l.is_none() {
            return l;
        }
        let inl = if l.inl == 0 { self.root } else { self.nested(l.inl) };
        Loc { inl, ..l }
    }

    fn nested(&mut self, callee_index: u32) -> u32 {
        let slot = callee_index as usize - 1;
        if self.memo[slot] != 0 {
            return self.memo[slot];
        }
        let sites: &'a [InlinedAt] = self.callee_sites;
        let site = &sites[slot];
        let inl = if site.call.inl == 0 { self.root } else { self.nested(site.call.inl) };
        self.caller_sites.push(InlinedAt { func: site.func.clone(), call: Loc { inl, ..site.call } });
        self.memo[slot] = self.caller_sites.len() as u32;
        self.memo[slot]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: u32, inl: u32) -> Loc {
        Loc { file: 0, line, col: 1, inl }
    }

    #[test]
    fn a_chain_of_two_survives_the_next_embedding() {
        // In `middle`, line 3 came from `inner`, which `middle` calls at line 7.
        let callee_sites = vec![InlinedAt { func: "inner".to_string(), call: at(7, 0) }];
        let mut caller_sites = Vec::new();
        let mut e = Embedding::new(&mut caller_sites, "middle", &callee_sites, at(20, 0));
        let l = e.loc(at(3, 1));
        assert_eq!(l.line, 3);
        assert_eq!(e.loc(at(3, 1)), l);
        let inner = &caller_sites[l.inl as usize - 1];
        assert_eq!((inner.func.as_str(), inner.call.line), ("inner", 7));
        let middle = &caller_sites[inner.call.inl as usize - 1];
        assert_eq!((middle.func.as_str(), middle.call), ("middle", at(20, 0)));
    }
}
