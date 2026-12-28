// SPDX-License-Identifier: MPL-2.0
//! What one address holds at the end of an iteration.

use super::linear::{Forms, Linear};
use super::shape::Shape;
use crate::fir::{FTy, Func, Inst, Op, Val};
use crate::fx::HashMap;
use crate::loadcse::{has_memory_effect, Entry, Facts, Root};

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Content {
    Value { val: Val, stored: bool },
    /// The phi of that block.
    Merged(usize),
}

#[derive(Clone)]
pub(super) struct Merge {
    pub block: usize,
    pub incoming: Vec<(usize, Content)>,
}

/// Floats stay out, as in `loadcse`.
pub(super) fn fits(ty: FTy) -> bool {
    !ty.is_float() && !matches!(ty, FTy::V128 | FTy::Void)
}

pub(super) struct Cell<'a> {
    f: &'a Func,
    forms: &'a Forms<'a>,
    facts: &'a Facts,
    address: Linear,
    ty: FTy,
    /// The object the address belongs to; its place in it is not known.
    object: Entry,
    merges: HashMap<usize, Merge>,
}

impl<'a> Cell<'a> {
    pub(super) fn new(f: &'a Func, forms: &'a Forms<'a>, facts: &'a Facts, root: Root, address: Linear, ty: FTy) -> Cell<'a> {
        let object = Entry { root, off: 0, size: ty.bytes(), ty, val: 0 };
        Cell { f, forms, facts, address, ty, object, merges: HashMap::default() }
    }

    pub(super) fn address(&self) -> &Linear {
        &self.address
    }

    pub(super) fn merges(&self) -> Vec<Merge> {
        let mut all: Vec<Merge> = self.merges.values().cloned().collect();
        all.sort_by_key(|m| m.block);
        all
    }

    /// Did the loop store the content on every path?
    pub(super) fn is_stored(&self, c: &Content) -> bool {
        match c {
            Content::Value { stored, .. } => *stored,
            Content::Merged(b) => self.merges[b].incoming.iter().all(|(_, c)| self.is_stored(c)),
        }
    }

    pub(super) fn at_the_end(&mut self, s: &Shape) -> Option<Content> {
        let mut out: HashMap<usize, Option<Content>> = HashMap::default();
        for &b in &s.order {
            let start = if b == s.head { None } else { self.merge(b, &s.preds[b], &out) };
            let end = self.f.blocks[b].insts.iter().fold(start, |c, i| self.after(c, i));
            out.insert(b, end);
        }
        let end = out.remove(&s.latch).flatten()?;
        self.keep_used(&end);
        Some(end)
    }

    fn merge(&mut self, block: usize, preds: &[usize], out: &HashMap<usize, Option<Content>>) -> Option<Content> {
        let incoming: Vec<(usize, Content)> =
            preds.iter().map(|p| Some((*p, out.get(p)?.clone()?))).collect::<Option<_>>()?;
        let first = incoming.first()?.1.clone();
        if incoming.iter().all(|(_, c)| *c == first) {
            return Some(first);
        }
        self.merges.insert(block, Merge { block, incoming });
        Some(Content::Merged(block))
    }

    fn keep_used(&mut self, end: &Content) {
        let mut used: HashMap<usize, Merge> = HashMap::default();
        let mut open = vec![end.clone()];
        while let Some(c) = open.pop() {
            let Content::Merged(b) = c else { continue };
            if let Some(m) = self.merges.remove(&b) {
                open.extend(m.incoming.iter().map(|(_, c)| c.clone()));
                used.insert(b, m);
            }
        }
        self.merges = used;
    }

    fn after(&self, content: Option<Content>, i: &Inst) -> Option<Content> {
        match (&i.op, i.dst) {
            (Op::Load { addr }, Some(dst)) if i.ty == self.ty && self.distance(*addr) == Some(0) => {
                content.or(Some(Content::Value { val: dst, stored: false }))
            }
            (Op::Store { addr, val }, _) => match self.distance(*addr) {
                Some(0) if i.ty == self.ty && self.f.val_ty(*val) == self.ty => {
                    Some(Content::Value { val: *val, stored: true })
                }
                Some(d) if d >= self.ty.bytes() as i64 || d <= -(i.ty.bytes() as i64) => content,
                Some(_) => None,
                None => content.filter(|_| self.is_elsewhere(i)),
            },
            (op, _) if has_memory_effect(op) => content.filter(|_| self.is_elsewhere(i)),
            _ => content,
        }
    }

    /// How far behind the cell `addr` lies.
    fn distance(&self, addr: Val) -> Option<i64> {
        self.forms.of(addr).distance(&self.address)
    }

    /// Does `i` write only objects other than the one of the cell?
    fn is_elsewhere(&self, i: &Inst) -> bool {
        let same_object = |addr: Val| self.facts.locate(addr).root == self.object.root;
        match &i.op {
            Op::Store { addr, .. } | Op::CopyMem { dst: addr, .. } if same_object(*addr) => false,
            op => !self.facts.may_write(op, i.ty, &self.object),
        }
    }
}
