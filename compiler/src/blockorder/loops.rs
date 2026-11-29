// SPDX-License-Identifier: MPL-2.0

use crate::fir::Func;
use crate::mem2reg::Dom;

pub(super) struct Loops {
    members: Vec<Vec<bool>>,
    innermost: Vec<Option<usize>>,
}

impl Loops {
    pub(super) fn find(f: &Func, preds: &[Vec<usize>], dom: &Dom) -> Loops {
        let n = f.blocks.len();
        let mut loop_of_header: Vec<Option<usize>> = vec![None; n];
        let mut members: Vec<Vec<bool>> = Vec::new();
        for (b, block) in f.blocks.iter().enumerate() {
            for s in block.term.successors() {
                let header = s as usize;
                if header >= n || !dom.has(b, header) {
                    continue;
                }
                let k = *loop_of_header[header].get_or_insert_with(|| {
                    members.push(vec![false; n]);
                    members.len() - 1
                });
                collect_body(&mut members[k], preds, header, b);
            }
        }
        let sizes: Vec<usize> = members.iter().map(|m| m.iter().filter(|x| **x).count()).collect();
        let innermost = (0..n)
            .map(|b| (0..members.len()).filter(|&k| members[k][b]).min_by_key(|&k| sizes[k]))
            .collect();
        Loops { members, innermost }
    }

    pub(super) fn leaves(&self, from: usize, to: usize) -> bool {
        self.innermost[from].is_some_and(|k| !self.members[k][to])
    }
}

fn collect_body(body: &mut [bool], preds: &[Vec<usize>], header: usize, latch: usize) {
    body[header] = true;
    if body[latch] {
        return;
    }
    body[latch] = true;
    let mut stack = vec![latch];
    while let Some(x) = stack.pop() {
        for &p in &preds[x] {
            if !body[p] {
                body[p] = true;
                stack.push(p);
            }
        }
    }
}
