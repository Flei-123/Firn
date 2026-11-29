// SPDX-License-Identifier: MPL-2.0

use crate::fir::{BlockId, Func, Inst, Term};

pub(crate) struct Threaded {
    pub(crate) func: Func,
    pub(crate) dead: Vec<bool>,
}

pub(crate) fn thread_empty_blocks(f: &Func, emits_nothing: &dyn Fn(&Inst) -> bool) -> Option<Threaded> {
    if disabled() {
        return None;
    }
    let n = f.blocks.len();
    if n == 0 || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return None;
    }
    let forwarders: Vec<bool> = (0..n).map(|b| is_forwarder(f, b, emits_nothing)).collect();
    let forward = final_targets(f, &forwarders);
    let mut skips_something = false;
    for block in &f.blocks {
        block.term.for_each_succ(|s| skips_something |= forward[s as usize] != s as usize);
    }
    if !skips_something {
        return None;
    }
    let mut func = f.clone();
    for block in &mut func.blocks {
        retarget(&mut block.term, &forward);
    }
    let mut referenced = vec![false; n];
    referenced[0] = true;
    for block in &func.blocks {
        block.term.for_each_succ(|s| referenced[s as usize] = true);
    }
    let dead = (0..n).map(|b| !referenced[b] && forwarders[b]).collect();
    Some(Threaded { func, dead })
}

fn disabled() -> bool {
    ["FIRN_NO_BLOCKORDER", "FIRN_NO_LAYOUT", "FIRN_NO_THREAD"].iter().any(|k| std::env::var_os(k).is_some())
        || crate::pgo::instrument::enabled()
        || crate::pgo::use_path().is_some()
}

fn is_forwarder(f: &Func, b: usize, emits_nothing: &dyn Fn(&Inst) -> bool) -> bool {
    matches!(f.blocks[b].term, Term::Br(t) if t as usize != b) && f.blocks[b].insts.iter().all(emits_nothing)
}

fn final_targets(f: &Func, forwarders: &[bool]) -> Vec<usize> {
    let n = f.blocks.len();
    (0..n)
        .map(|start| {
            let mut at = start;
            for _ in 0..n {
                match f.blocks[at].term {
                    Term::Br(t) if forwarders[at] => at = t as usize,
                    _ => return at,
                }
            }
            start
        })
        .collect()
}

fn retarget(term: &mut Term, forward: &[usize]) {
    let go = |b: &mut BlockId| *b = forward[*b as usize] as BlockId;
    match term {
        Term::Br(t) => go(t),
        Term::BrCond { then_bb, else_bb, .. } => {
            go(then_bb);
            go(else_bb);
        }
        Term::Switch { cases, default, .. } => {
            cases.iter_mut().for_each(|(_, t)| go(t));
            go(default);
        }
        Term::Ret(_) | Term::Unset => {}
    }
}
