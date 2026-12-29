// SPDX-License-Identifier: MPL-2.0
//! The loops the pass looks at: innermost, one latch, a preheader.

use crate::fir::Func;
use crate::fx::HashSet;
use crate::licm::{natural_loop, preheader_of};
use std::rc::Rc;

/// A larger body has little to gain from one load less.
const MAX_BLOCKS: usize = 12;

pub(super) struct Shape {
    pub head: usize,
    pub latch: usize,
    pub pre: usize,
    /// The body, every block behind its predecessors (the back edge aside).
    pub order: Vec<usize>,
    pub preds: Rc<Vec<Vec<usize>>>,
}

pub(super) fn innermost(f: &Func) -> Vec<Shape> {
    let backward = |(b, block): (usize, &crate::fir::Block)| block.term.successors().iter().any(|s| *s as usize <= b);
    if !f.blocks.iter().enumerate().any(backward) {
        return Vec::new();
    }
    let preds = Rc::new(crate::mem2reg::preds(f));
    let dom = crate::mem2reg::dominators(f);
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (head, from) in preds.iter().enumerate() {
        edges.extend(from.iter().filter(|b| dom.has(**b, head)).map(|b| (head, *b)));
    }
    let heads: HashSet<usize> = edges.iter().map(|(h, _)| *h).collect();
    let single = |h: usize| edges.iter().filter(|(x, _)| *x == h).count() == 1;
    let mut shapes = Vec::new();
    for &(head, latch) in edges.iter().filter(|(h, _)| single(*h)) {
        let body = natural_loop(head, latch, &preds);
        if body.len() > MAX_BLOCKS || body.iter().any(|b| *b != head && heads.contains(b)) {
            continue;
        }
        if let Some(pre) = preheader_of(f, head, &body, &preds) {
            let order = forward(f, head, &body);
            shapes.push(Shape { head, latch, pre, order, preds: preds.clone() });
        }
    }
    shapes
}

fn forward(f: &Func, head: usize, body: &HashSet<usize>) -> Vec<usize> {
    fn visit(f: &Func, b: usize, body: &HashSet<usize>, seen: &mut HashSet<usize>, out: &mut Vec<usize>) {
        if !body.contains(&b) || !seen.insert(b) {
            return;
        }
        for s in f.blocks[b].term.successors() {
            visit(f, s as usize, body, seen, out);
        }
        out.push(b);
    }
    let mut order = Vec::new();
    visit(f, head, body, &mut HashSet::default(), &mut order);
    order.reverse();
    order
}
