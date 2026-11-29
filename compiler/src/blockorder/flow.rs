// SPDX-License-Identifier: MPL-2.0

use super::loops::Loops;
use crate::mem2reg::Dom;
use crate::fir::{CmpOp, Func, Op, Term, Val};
use crate::fx::HashMap;

const EXIT_PROBABILITY: f64 = 0.1;
const NEGATIVE_PROBABILITY: f64 = 0.1;
const EQUAL_PROBABILITY: f64 = 0.35;
const NEUTRAL_PROBABILITY: f64 = 0.5;
const MAX_SWEEPS: usize = 200;
const CONVERGED: f64 = 1e-6;
const FREQUENCY_CAP: f64 = 1e12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Jump,
    Then,
    Else,
    Case,
    Default,
}

pub(super) struct Edge {
    pub from: usize,
    pub to: usize,
    pub prob: f64,
    pub kind: Kind,
    pub back: bool,
}

pub(super) struct Flow {
    pub freq: Vec<f64>,
    pub edges: Vec<Edge>,
}

impl Flow {
    pub(super) fn solve(f: &Func, loops: &Loops, dom: &Dom) -> Flow {
        let n = f.blocks.len();
        let edges = edges_of(f, loops, dom);
        let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (k, e) in edges.iter().enumerate() {
            incoming[e.to].push(k);
            outgoing[e.from].push(e.to);
        }
        let mut freq = vec![0.0f64; n];
        let order = reverse_postorder(&outgoing);
        for _ in 0..MAX_SWEEPS {
            let mut change = 0.0f64;
            for &b in &order {
                let seed = if b == 0 { 1.0 } else { 0.0 };
                let sum: f64 = incoming[b].iter().map(|&k| freq[edges[k].from] * edges[k].prob).sum();
                let x = (seed + sum).min(FREQUENCY_CAP);
                change = change.max((x - freq[b]).abs() / (1.0 + x));
                freq[b] = x;
            }
            if change < CONVERGED {
                break;
            }
        }
        Flow { freq, edges }
    }

    pub(super) fn weight(&self, e: &Edge) -> f64 {
        self.freq[e.from] * e.prob
    }
}

fn edges_of(f: &Func, loops: &Loops, dom: &Dom) -> Vec<Edge> {
    let n = f.blocks.len();
    let consts = constants(f);
    let mut edges = Vec::new();
    let mut push = |from: usize, to: u32, prob: f64, kind: Kind| {
        if (to as usize) < n {
            edges.push(Edge { from, to: to as usize, prob, kind, back: dom.has(from, to as usize) });
        }
    };
    for (b, block) in f.blocks.iter().enumerate() {
        match &block.term {
            Term::Br(t) => push(b, *t, 1.0, Kind::Jump),
            Term::BrCond { cond, then_bb, else_bb } => {
                let p = then_probability(f, b, *cond, (*then_bb as usize, *else_bb as usize), loops, &consts);
                push(b, *then_bb, p, Kind::Then);
                push(b, *else_bb, 1.0 - p, Kind::Else);
            }
            Term::Switch { cases, default, .. } => {
                let share = 1.0 / (cases.len() as f64 + 1.0);
                for (_, t) in cases {
                    push(b, *t, share, Kind::Case);
                }
                push(b, *default, share, Kind::Default);
            }
            Term::Ret(_) | Term::Unset => {}
        }
    }
    edges
}

fn constants(f: &Func) -> HashMap<Val, i128> {
    let mut map = HashMap::default();
    for block in &f.blocks {
        for inst in &block.insts {
            if let (Op::Const(c), Some(d)) = (&inst.op, inst.dst) {
                map.insert(d, *c);
            }
        }
    }
    map
}

fn then_probability(
    f: &Func,
    b: usize,
    cond: Val,
    (then_bb, else_bb): (usize, usize),
    loops: &Loops,
    consts: &HashMap<Val, i128>,
) -> f64 {
    match (loops.leaves(b, then_bb), loops.leaves(b, else_bb)) {
        (true, false) => return EXIT_PROBABILITY,
        (false, true) => return 1.0 - EXIT_PROBABILITY,
        _ => {}
    }
    compare_probability(f, b, cond, consts).unwrap_or(NEUTRAL_PROBABILITY)
}

fn compare_probability(f: &Func, b: usize, cond: Val, consts: &HashMap<Val, i128>) -> Option<f64> {
    let (op, ty, limit) = f.blocks[b].insts.iter().rev().find_map(|i| match (&i.op, i.dst) {
        (Op::Cmp { op, ty, b: limit, .. }, Some(d)) if d == cond => Some((*op, *ty, *limit)),
        _ => None,
    })?;
    if ty.is_float() {
        return None;
    }
    match op {
        CmpOp::Eq => return Some(EQUAL_PROBABILITY),
        CmpOp::Ne => return Some(1.0 - EQUAL_PROBABILITY),
        _ => {}
    }
    if !ty.signed() {
        return None;
    }
    sign_probability(op, *consts.get(&limit)?)
}

fn sign_probability(op: CmpOp, limit: i128) -> Option<f64> {
    let negative_when_true = match op {
        CmpOp::Lt => limit <= 0,
        CmpOp::Le => limit < 0,
        _ => false,
    };
    let nonnegative_when_true = match op {
        CmpOp::Ge => limit <= 0,
        CmpOp::Gt => limit < 0,
        _ => false,
    };
    if negative_when_true {
        Some(NEGATIVE_PROBABILITY)
    } else if nonnegative_when_true {
        Some(1.0 - NEGATIVE_PROBABILITY)
    } else {
        None
    }
}

fn reverse_postorder(outgoing: &[Vec<usize>]) -> Vec<usize> {
    let n = outgoing.len();
    let mut seen = vec![false; n];
    let mut post = Vec::with_capacity(n);
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    seen[0] = true;
    while let Some(top) = stack.last_mut() {
        let (b, k) = *top;
        if k < outgoing[b].len() {
            top.1 += 1;
            let s = outgoing[b][k];
            if !seen[s] {
                seen[s] = true;
                stack.push((s, 0));
            }
        } else {
            post.push(b);
            stack.pop();
        }
    }
    post.reverse();
    post
}
