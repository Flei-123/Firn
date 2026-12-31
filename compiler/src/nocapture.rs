// SPDX-License-Identifier: MPL-2.0
//! `nocapture` -- which parameters a function never keeps.
//!
//! A pointer parameter is CAPTURED when a copy of it may outlive the call or
//! reach memory: it is stored, returned, handed to the system, to a thread, to
//! an indirect call or to a function that captures it. After a call with a
//! parameter that is not captured no other pointer to the object exists, so
//! `loadcse` and `licm` keep the length and the data pointer of a local `Vec`
//! in registers although `vec_push` got its address.
//!
//! All modules of one program are merged into one `fir::Module`; a name that is
//! not in the table (a function made by a later pass, foreign code) captures.
//! The passes only ever remove uses of a parameter, so the answer taken after
//! the first clean-up (before it every parameter is stored in a slot) stays valid.
//! Switch: `FIRN_NO_NOCAPTURE`.

use crate::fir::{Func, Module, Op, Term, Val};
use crate::fx::HashMap;
use std::cell::RefCell;
use std::sync::Arc;

/// One bit per parameter; the ones beyond the last bit count as captured.
type Params = u64;
const MAX_PARAMS: usize = Params::BITS as usize;

pub type Captures = Arc<HashMap<String, Params>>;

thread_local! {
    static CAPTURES: RefCell<Option<Captures>> = const { RefCell::new(None) };
}

pub fn get() -> Option<Captures> {
    CAPTURES.with(|c| c.borrow().clone())
}

pub fn set(v: Option<Captures>) {
    CAPTURES.with(|c| *c.borrow_mut() = v);
}

/// Does `callee` keep its argument number `arg`?
pub fn keeps(captures: &Option<Captures>, callee: &str, arg: usize) -> bool {
    let known = captures.as_ref().and_then(|c| c.get(callee));
    arg >= MAX_PARAMS || known.map_or(true, |mask| mask & (1 << arg) != 0)
}

pub fn install(m: &Module) {
    let off = std::env::var_os("FIRN_NO_NOCAPTURE").is_some();
    set((!off).then(|| Arc::new(solve(m))));
}

/// Per function: does it pass the address of a local to a parameter that is not
/// kept? Only such a function reads more out of the table than it could without it.
pub fn sharpened(funcs: &[Func]) -> Vec<bool> {
    // The table is thread local: the workers get it by reference.
    let captures = get();
    crate::parfn::map_slice(funcs, |f| sharpens(f, &captures))
}

fn sharpens(f: &Func, captures: &Option<Captures>) -> bool {
    let mut local = vec![false; f.val_types.len()];
    // Block order is definition order for the address chains that matter; a miss
    // only costs speed.
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        let from_local = match &i.op {
            Op::Alloca { .. } => true,
            Op::PtrAdd { base, .. } => local[*base as usize],
            Op::Call { name, args } => {
                if args.iter().enumerate().any(|(arg, v)| local[*v as usize] && !keeps(captures, name, arg)) {
                    return true;
                }
                false
            }
            _ => false,
        };
        if let Some(d) = i.dst.filter(|_| from_local) {
            local[d as usize] = true;
        }
    }
    false
}

/// `params` of the caller are argument number `arg` of the function with id
/// `callee`; `None` is a name outside the module, which captures.
struct Passed {
    callee: Option<usize>,
    arg: usize,
    params: Params,
}

struct Summary {
    captured: Params,
    passed: Vec<Passed>,
}

/// The masks only grow, so the least fixed point is reached. Every build solves
/// the whole program: the bodies are read on several threads, and the fixed
/// point works on ids so that it never touches a name.
fn solve(m: &Module) -> HashMap<String, Params> {
    let mut ids: HashMap<&str, usize> = HashMap::default();
    for f in &m.funcs {
        let next = ids.len();
        ids.entry(&f.name).or_insert(next);
    }
    let summaries = crate::parfn::map_slice(&m.funcs, |f| (ids[f.name.as_str()], summarize(f, &ids)));
    let mut captured: Vec<Params> = vec![0; ids.len()];
    for (id, s) in &summaries {
        captured[*id] |= s.captured;
    }
    loop {
        let mut grew = false;
        for (id, s) in &summaries {
            for p in &s.passed {
                let kept = p.arg >= MAX_PARAMS || p.callee.map_or(true, |c| captured[c] & (1 << p.arg) != 0);
                if kept && captured[*id] | p.params != captured[*id] {
                    captured[*id] |= p.params;
                    grew = true;
                }
            }
        }
        if !grew {
            return ids.into_iter().map(|(name, id)| (name.to_string(), captured[id])).collect();
        }
    }
}

fn summarize(f: &Func, ids: &HashMap<&str, usize>) -> Summary {
    let from = derived(f);
    let of = |v: Val| from.get(v as usize).copied().unwrap_or(0);
    let mut s = Summary { captured: 0, passed: Vec::new() };
    let mut uses: Vec<Val> = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Load { .. } | Op::Cmp { .. } | Op::CopyMem { .. } | Op::MemCopy { .. } => {}
                Op::Simd { kind, .. } if kind.loads() => {}
                Op::Store { val, .. } => s.captured |= of(*val),
                Op::Call { name, args } => {
                    for (arg, v) in args.iter().enumerate().filter(|(_, v)| of(**v) != 0) {
                        s.passed.push(Passed { callee: ids.get(name.as_str()).copied(), arg, params: of(*v) });
                    }
                }
                op if carries(op) => {}
                op => {
                    uses.clear();
                    op.uses(&mut uses);
                    s.captured |= uses.iter().fold(0, |m, v| m | of(*v));
                }
            }
        }
        if let Term::Ret(Some(v)) = &b.term {
            s.captured |= of(*v);
        }
    }
    s
}

/// Operations whose only effect is their result.
fn carries(op: &Op) -> bool {
    match op {
        Op::Simd { kind, .. } => kind.is_pure(),
        Op::Load { .. } | Op::Alloca { .. } | Op::GlobalAddr { .. } => false,
        op => !crate::loadcse::has_memory_effect(op),
    }
}

/// Per value the parameters it is computed from. A comparison tells nothing
/// that a pointer could be made of again.
fn derived(f: &Func) -> Vec<Params> {
    let mut from: Vec<Params> = vec![0; f.val_types.len()];
    for p in 0..f.params.len().min(from.len()) {
        from[p] = if p < MAX_PARAMS { 1 << p } else { 0 };
    }
    let mut uses: Vec<Val> = Vec::new();
    loop {
        let mut grew = false;
        for i in f.blocks.iter().flat_map(|b| &b.insts) {
            let Some(d) = i.dst else { continue };
            if matches!(i.op, Op::Cmp { .. }) || !carries(&i.op) {
                continue;
            }
            uses.clear();
            i.op.uses(&mut uses);
            let mask = uses.iter().fold(0, |m, v| m | from[*v as usize]);
            if from[d as usize] | mask != from[d as usize] {
                from[d as usize] |= mask;
                grew = true;
            }
        }
        if !grew {
            return from;
        }
    }
}

#[cfg(test)]
#[path = "nocapture_tests.rs"]
mod tests;
