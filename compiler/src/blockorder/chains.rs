// SPDX-License-Identifier: MPL-2.0

use super::flow::{Flow, Kind};
use std::cmp::Reverse;

const BUCKETS_PER_OCTAVE: i32 = 4;
const MANTISSA_MASK: u64 = 0x000f_ffff_ffff_ffff;
const ONE_EXPONENT: u64 = 1023u64 << 52;
const ROUNDING_STEPS: [f64; 4] = [1.0905077326652577, 1.2968395546510096, 1.5422108254079407, 1.8340080864093424];
const NEGLIGIBLE: f64 = 1e-30;

struct Candidate {
    bucket: i32,
    target_preds: usize,
    rank: u8,
    from: usize,
    to: usize,
}

struct Links {
    next: Vec<Option<usize>>,
    prev: Vec<Option<usize>>,
    root: Vec<usize>,
}

impl Links {
    fn new(n: usize) -> Links {
        Links { next: vec![None; n], prev: vec![None; n], root: (0..n).collect() }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.root[x] != x {
            self.root[x] = self.root[self.root[x]];
            x = self.root[x];
        }
        x
    }

    fn join(&mut self, tail: usize, head: usize) {
        if self.next[tail].is_some() || self.prev[head].is_some() {
            return;
        }
        let (a, b) = (self.find(tail), self.find(head));
        if a == b {
            return;
        }
        self.next[tail] = Some(head);
        self.prev[head] = Some(tail);
        self.root[b] = a;
    }
}

pub(super) fn bucket(x: f64) -> i32 {
    if !(x > NEGLIGIBLE) {
        return i32::MIN;
    }
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32 - 1023;
    let mantissa = f64::from_bits((bits & MANTISSA_MASK) | ONE_EXPONENT);
    exponent * BUCKETS_PER_OCTAVE + ROUNDING_STEPS.iter().filter(|&&step| mantissa >= step).count() as i32
}

fn rank(kind: Kind) -> u8 {
    match kind {
        Kind::Jump | Kind::Then | Kind::Default => 0,
        Kind::Else => 1,
        Kind::Case => 2,
    }
}

pub(super) fn place(flow: &Flow, preds: &[Vec<usize>]) -> Vec<usize> {
    let n = flow.freq.len();
    let mut candidates: Vec<Candidate> = flow
        .edges
        .iter()
        .filter(|e| e.to != 0 && !e.back && e.kind != Kind::Case)
        .map(|e| Candidate {
            bucket: bucket(flow.weight(e)),
            target_preds: preds[e.to].len(),
            rank: rank(e.kind),
            from: e.from,
            to: e.to,
        })
        .collect();
    candidates.sort_by_key(|c| (Reverse(c.bucket), c.target_preds, c.rank, c.from, c.to));
    let mut links = Links::new(n);
    for c in &candidates {
        links.join(c.from, c.to);
    }
    chain_order(&links, &flow.freq)
}

fn chain_order(links: &Links, freq: &[f64]) -> Vec<usize> {
    let n = freq.len();
    let mut chains: Vec<(i32, usize, Vec<usize>)> = Vec::new();
    for head in (0..n).filter(|&b| links.prev[b].is_none()) {
        let mut members = vec![head];
        while let Some(t) = links.next[*members.last().unwrap_or(&head)] {
            members.push(t);
        }
        let hottest = members.iter().map(|&b| freq[b]).fold(0.0f64, f64::max);
        chains.push((bucket(hottest), head, members));
    }
    chains.sort_by_key(|(hot, head, _)| (*head != 0, Reverse(*hot), *head));
    chains.into_iter().flat_map(|(_, _, members)| members).collect()
}
