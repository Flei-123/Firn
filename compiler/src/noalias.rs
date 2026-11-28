// SPDX-License-Identifier: MPL-2.0

use crate::fir::{Func, Op, Term, Val};
use crate::fx::HashSet;

pub(crate) struct NoAlias {
    based: Vec<(Val, HashSet<Val>)>,
}

impl NoAlias {
    pub(crate) fn none() -> NoAlias {
        NoAlias { based: Vec::new() }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.based.is_empty()
    }

    pub(crate) fn disjoint(&self, a: Val, b: Val) -> bool {
        self.based.iter().any(|(x, set)| {
            let a_in = a == *x || set.contains(&a);
            let b_in = b == *x || set.contains(&b);
            a_in != b_in
        })
    }
}

fn unmodelled(op: &Op) -> bool {
    matches!(
        op,
        Op::Asm { .. }
            | Op::Syscall { .. }
            | Op::ThreadSpawn { .. }
            | Op::MmioStore { .. }
            | Op::AtomicAdd { .. }
            | Op::AtomicCas { .. }
    )
}

fn based_on(f: &Func, x: Val) -> Option<HashSet<Val>> {
    let mut set: HashSet<Val> = HashSet::default();
    let mut buf: Vec<Val> = Vec::new();
    loop {
        let mut grew = false;
        for b in &f.blocks {
            for i in &b.insts {
                let Some(d) = i.dst else { continue };
                if set.contains(&d) || matches!(i.op, Op::Load { .. }) {
                    continue;
                }
                buf.clear();
                i.op.uses(&mut buf);
                if buf.iter().any(|v| *v == x || set.contains(v)) {
                    set.insert(d);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    let derived = |v: &Val| *v == x || set.contains(v);
    for b in &f.blocks {
        for i in &b.insts {
            if let Op::Store { val, .. } = &i.op {
                if derived(val) {
                    return None;
                }
            }
            if unmodelled(&i.op) {
                buf.clear();
                i.op.uses(&mut buf);
                if buf.iter().any(derived) {
                    return None;
                }
            }
        }
        if let Term::Ret(Some(v)) = &b.term {
            if derived(v) {
                return None;
            }
        }
    }
    Some(set)
}

pub(crate) fn analyse(f: &Func) -> NoAlias {
    if f.noalias.is_empty() || crate::target::active() != crate::target::Target::X86_64 || std::env::var_os("FIRN_NO_NOALIAS").is_some() {
        return NoAlias::none();
    }
    let mut params: Vec<Val> = f.noalias.iter().copied().collect();
    params.sort_unstable();
    let mut based: Vec<(Val, HashSet<Val>)> = Vec::new();
    for x in params {
        if let Some(set) = based_on(f, x) {
            based.push((x, set));
        }
    }
    NoAlias { based }
}
