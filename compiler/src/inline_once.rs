// SPDX-License-Identifier: MPL-2.0
//! `inline_once` -- a function with exactly ONE live call site in the whole module, that site
//! inside a loop of the caller, is embedded however big it is (within `MAX_BODY_*`): the
//! call, the frame setup and the register saves are paid per iteration for nothing, and
//! the function itself disappears from the output. Not for exported functions, functions
//! whose address is taken, method table targets, recursive ones, bodies with inline asm.
//! Switch: `FIRN_NO_INLINE_ONCE=1`.

use crate::fir::{Func, Module, Op, Term, Val};
use crate::fx::HashMap;
use crate::inline::{allowed_at_all, inline_one, loop_blocks, name_index};
use crate::inline_graph::CallGraph;

const MAX_BODY_INSTS: usize = 160;
const MAX_BODY_BLOCKS: usize = 24;
const MAX_CALLER_INSTS: usize = 12000;

/// Where each function is called from, as far as the pruned module will still call it.
struct Sites {
    calls: Vec<u32>,
    /// one calling function; the only one where `calls` is 1
    home: Vec<usize>,
    /// must stay callable by name or address
    pinned: Vec<bool>,
}

fn find_call(m: &Module, ci: usize, name: &str) -> Option<(usize, usize)> {
    for (bi, b) in m.funcs[ci].blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            if let Op::Call { name: n, .. } = &i.op {
                if n == name {
                    return Some((bi, ii));
                }
            }
        }
    }
    None
}

fn returns(f: &Func) -> impl Iterator<Item = Option<Val>> + '_ {
    f.blocks.iter().filter_map(|b| match b.term {
        Term::Ret(v) => Some(v),
        _ => None,
    })
}

fn instructions(f: &Func) -> impl Iterator<Item = &crate::fir::Inst> {
    f.blocks.iter().flat_map(|b| &b.insts)
}

/// Functions that can end up in the collector through direct calls.
fn reaching_collector(m: &Module, idx: &HashMap<String, usize>) -> Vec<bool> {
    let mut reaches: Vec<bool> =
        m.funcs.iter().map(|f| instructions(f).any(|i| matches!(i.op, Op::GcAddr { .. }))).collect();
    loop {
        let mut grew = false;
        for (i, f) in m.funcs.iter().enumerate() {
            if reaches[i] {
                continue;
            }
            reaches[i] = instructions(f).any(|inst| match &inst.op {
                Op::Call { name, .. } => idx.get(name.as_str()).is_some_and(|&g| reaches[g]),
                _ => false,
            });
            grew |= reaches[i];
        }
        if !grew {
            return reaches;
        }
    }
}

/// The embedded result travels through a slot. Several returns of one value (the result
/// pointer of an aggregate) cost nothing, but such a body must not reach the collector: its
/// pointers would stay in the caller's frame, where the conservative scan takes them for live.
fn result_ok(f: &Func, collects: bool) -> bool {
    if f.ret == crate::fir::FTy::Void {
        return true;
    }
    let mut values = returns(f);
    let Some(first) = values.next() else { return false };
    let mut more = values.peekable();
    more.peek().is_none() || (!collects && more.all(|v| v == first))
}

fn body_ok(f: &Func, collects: bool) -> bool {
    if !allowed_at_all(f) || f.inline_hint == Some(false) {
        return false;
    }
    if f.inst_count() > MAX_BODY_INSTS || f.blocks.len() > MAX_BODY_BLOCKS {
        return false;
    }
    if !result_ok(f, collects) {
        return false;
    }
    !f.blocks.iter().any(|b| {
        b.insts.iter().any(|i| {
            matches!(i.op, Op::Asm { .. } | Op::GcAddr { .. } | Op::ThreadSpawn { .. } | Op::ThreadSelf)
        })
    })
}

fn pin_roots(m: &Module, idx: &HashMap<String, usize>, pinned: &mut [bool]) {
    for (i, f) in m.funcs.iter().enumerate() {
        if f.interrupt || crate::prune::is_entry(&f.name) {
            pinned[i] = true;
        }
    }
    let named = crate::prune::root_names().into_iter().chain(crate::own::fir::root_names());
    for s in named.chain([crate::thread::ENTRY.to_string()]) {
        if let Some(&i) = idx.get(s.as_str()) {
            pinned[i] = true;
        }
    }
}

fn survey(m: &Module, idx: &HashMap<String, usize>) -> Sites {
    let n = m.funcs.len();
    let labels: HashMap<String, usize> =
        m.funcs.iter().enumerate().map(|(i, f)| (crate::codegen_x86::label(&f.name), i)).collect();
    let mut sites = Sites { calls: vec![0; n], home: vec![usize::MAX; n], pinned: vec![false; n] };
    pin_roots(m, idx, &mut sites.pinned);
    // calls out of dead code (a wrapper nobody uses) vanish with it and must not count
    let live = crate::prune::reachable_functions(m);
    for (ci, f) in m.funcs.iter().enumerate().filter(|(ci, _)| live[*ci]) {
        for i in f.blocks.iter().flat_map(|b| &b.insts) {
            match &i.op {
                Op::Call { name, .. } => {
                    if let Some(&g) = idx.get(name.as_str()) {
                        sites.calls[g] += 1;
                        sites.home[g] = ci;
                    }
                }
                Op::FnRef { name } => {
                    if let Some(&g) = idx.get(name.as_str()) {
                        sites.pinned[g] = true;
                    }
                }
                Op::Asm { template, .. } => crate::prune::idents(template, |s| {
                    if let Some(&g) = labels.get(s) {
                        sites.pinned[g] = true;
                    }
                }),
                _ => {}
            }
        }
    }
    sites
}

/// Embeds `g` at its call site in `ci` if that site is on a loop.
fn try_embed(m: &mut Module, ci: usize, g: usize) -> bool {
    let name = m.funcs[g].name.clone();
    let Some((bi, ii)) = find_call(m, ci, &name) else { return false };
    let caller = &m.funcs[ci];
    if caller.constant_time
        || !caller.secret.is_empty()
        || caller.inst_count() + m.funcs[g].inst_count() > MAX_CALLER_INSTS
        || caller.blocks.iter().enumerate().any(|(k, b)| b.id as usize != k)
    {
        return false;
    }
    let inst = &caller.blocks[bi].insts[ii];
    let Op::Call { args, .. } = &inst.op else { return false };
    if args.len() != m.funcs[g].params.len() || (inst.dst.is_some() && m.funcs[g].ret == crate::fir::FTy::Void) {
        return false;
    }
    if !loop_blocks(caller)[bi] {
        return false;
    }
    inline_one(m, ci, bi, ii, g);
    true
}

pub fn run(m: &mut Module) -> Vec<usize> {
    if std::env::var_os("FIRN_NO_INLINE_ONCE").is_some() || crate::target::shared() || crate::prof::is_kernel() {
        return Vec::new();
    }
    let n = m.funcs.len();
    let idx = name_index(m);
    let Sites { calls, mut home, pinned } = survey(m, &idx);
    let collects = reaching_collector(m, &idx);
    let mut cands: Vec<usize> = (0..n)
        .filter(|&g| calls[g] == 1 && !pinned[g] && home[g] != g && body_ok(&m.funcs[g], collects[g]))
        .collect();
    if cands.is_empty() {
        return Vec::new();
    }
    cands.sort_by_key(|&g| m.funcs[g].inst_count());
    let cg = CallGraph::new(m, &idx);
    let mut changed: Vec<usize> = Vec::new();
    // Again after every success: a callee whose only caller has just moved into a loop
    // (a chain of single calls, the callee smaller than its caller) qualifies only then.
    loop {
        let before = cands.len();
        cands.retain(|&g| {
            let ci = home[g];
            if ci == usize::MAX || ci == g || cg.calls_back(g, ci) || cg.self_recursive(ci) || !try_embed(m, ci, g) {
                return true;
            }
            for h in home.iter_mut().filter(|h| **h == g) {
                *h = ci;
            }
            changed.push(ci);
            false
        });
        if cands.len() == before {
            break;
        }
    }
    changed.sort();
    changed.dedup();
    changed
}
