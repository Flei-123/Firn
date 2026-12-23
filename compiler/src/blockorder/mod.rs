// SPDX-License-Identifier: MPL-2.0

mod chains;
mod flow;
mod loops;
mod thread;
#[cfg(test)]
mod tests;

use crate::fir::Func;

pub(crate) use thread::{thread_empty_blocks, Threaded};

const MIN_BLOCKS: usize = 3;
const MAX_BLOCKS: usize = 4096;

pub(crate) fn order(f: &Func) -> Option<Vec<usize>> {
    if std::env::var_os("FIRN_NO_BLOCKORDER").is_some() || std::env::var_os("FIRN_NO_LAYOUT").is_some() {
        return None;
    }
    let n = f.blocks.len();
    if !(MIN_BLOCKS..=MAX_BLOCKS).contains(&n) || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return None;
    }
    let preds = crate::mem2reg::preds(f);
    let dom = crate::mem2reg::dominators(f);
    let loops = loops::Loops::find(f, &preds, &dom);
    let flow = flow::Flow::solve(f, &loops, &dom);
    let order = chains::place(&flow, &preds);
    is_layout(&order, n).then_some(order)
}

fn is_layout(order: &[usize], n: usize) -> bool {
    if order.len() != n || order.first() != Some(&0) {
        return false;
    }
    let mut seen = vec![false; n];
    order.iter().all(|&b| b < n && !std::mem::replace(&mut seen[b], true))
}
