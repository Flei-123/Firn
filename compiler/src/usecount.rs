// SPDX-License-Identifier: MPL-2.0
use crate::fir::{Func, Term, Val};

pub(crate) fn counts(f: &Func) -> Vec<u32> {
    let mut uses = vec![0u32; f.val_types.len()];
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for u in &buf {
                if let Some(c) = uses.get_mut(*u as usize) {
                    *c += 1;
                }
            }
        }
        if let Some(v) = terminator_use(&b.term) {
            if let Some(c) = uses.get_mut(v as usize) {
                *c += 1;
            }
        }
    }
    uses
}

pub(crate) fn definitions(f: &Func) -> Vec<u32> {
    let mut defs = vec![0u32; f.val_types.len()];
    for d in f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| i.dst) {
        if let Some(c) = defs.get_mut(d as usize) {
            *c += 1;
        }
    }
    defs
}

pub(crate) fn terminator_use(t: &Term) -> Option<Val> {
    match t {
        Term::BrCond { cond, .. } => Some(*cond),
        Term::Switch { val, .. } => Some(*val),
        Term::Ret(Some(v)) => Some(*v),
        _ => None,
    }
}
