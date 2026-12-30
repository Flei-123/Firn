// SPDX-License-Identifier: MPL-2.0
//! The least fixed point of the sets over the call graph. It runs in layers,
//! so that the remembered cause of every bit is on a shortest chain and the
//! chains cannot loop. firnc1 (`effectsolve.fi`) visits in the same order.

use crate::fir::{Func, Loc, Module, Op, Val};
use crate::fx::HashMap;

use super::origin::{Origin, Origins};
use super::syscall_table::{self, Syscall};
use super::set::Set;
use super::State;

const RUNTIME_PREFIX: &str = "__gc_";

/// Descriptor parameters are a bit mask; later parameters are unresolved.
const MAX_FD_PARAM: u32 = 32;

#[derive(Clone)]
pub(super) enum Cause {
    /// An instruction of the function itself.
    Own(String),
    /// The function's own `assumes`.
    Assumed,
    Call(usize),
    /// The call hands the callee a descriptor that decides the bit.
    Descriptor(usize, Option<i128>),
}

#[derive(Clone)]
pub(super) struct Witness {
    pub cause: Cause,
    pub at: Loc,
}

#[derive(Default)]
pub(super) struct Summary {
    pub set: Set,
    /// Parameters the function uses as a file descriptor.
    pub fds: u32,
    pub why: [Option<Witness>; Set::BIT_COUNT],
}

impl Summary {
    fn add(&mut self, set: Set, cause: Cause, at: Loc) -> bool {
        let new = set.without(self.set);
        for bit in new.indices() {
            self.why[bit] = Some(Witness { cause: cause.clone(), at });
        }
        self.set = self.set.union(set);
        !new.is_empty()
    }
}

struct Site<'a> {
    callee: usize,
    args: &'a [Val],
    at: Loc,
}

struct Node<'a> {
    origins: Origins<'a>,
    sites: Vec<Site<'a>>,
    /// Descriptor operations of this function on what a call returned.
    returned: Vec<(Val, Cause, Loc)>,
}

enum Update {
    Effect(Set, Cause, Loc),
    Fd(u32),
}

pub(super) fn run(module: &Module, state: &State) -> Vec<Summary> {
    let index: HashMap<&str, usize> = module.funcs.iter().enumerate().map(|(i, f)| (f.name.as_str(), i)).collect();
    let mut sums = Vec::with_capacity(module.funcs.len());
    let mut nodes = Vec::with_capacity(module.funcs.len());
    for f in &module.funcs {
        let (sum, node) = direct(f, &index, state);
        sums.push(sum);
        nodes.push(node);
    }
    loop {
        while step(&nodes, &mut sums) {}
        if !settle(&nodes, &index, &mut sums) {
            return sums;
        }
    }
}

/// A descriptor that a call returned is accounted for if that function reaches
/// something that hands out descriptors. Decided when the sets are complete.
fn settle(nodes: &[Node], index: &HashMap<&str, usize>, sums: &mut [Summary]) -> bool {
    let creators = Set::FS.union(Set::NET).union(Set::PROCESS);
    let mut updates = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        let passed = node.sites.iter().flat_map(|site| {
            let found = |k: u32| site.args.get(k as usize).map(|a| node.origins.of(*a));
            (0..MAX_FD_PARAM).filter(|k| sums[site.callee].fds & (1 << k) != 0).filter_map(move |k| match found(k) {
                Some(Origin::Returned(v)) => Some((v, Cause::Descriptor(site.callee, None), site.at)),
                _ => None,
            })
        });
        for (value, cause, at) in node.returned.iter().cloned().chain(passed) {
            let from = node.origins.callee(value).and_then(|name| index.get(name));
            if from.map_or(true, |&f| sums[f].set.bits() & creators.bits() == 0) {
                updates.push((i, cause, at));
            }
        }
    }
    let mut changed = false;
    for (i, cause, at) in updates {
        changed |= sums[i].add(Set::UNKNOWN, cause, at);
    }
    changed
}

/// One layer: everything that follows from the sets of the layer before.
fn step(nodes: &[Node], sums: &mut [Summary]) -> bool {
    let mut updates = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        for site in &node.sites {
            let callee = &sums[site.callee];
            let new = callee.set.without(sums[i].set);
            if !new.is_empty() {
                updates.push((i, Update::Effect(new, Cause::Call(site.callee), site.at)));
            }
            for k in (0..MAX_FD_PARAM).filter(|k| callee.fds & (1 << k) != 0) {
                let found = match site.args.get(k as usize) {
                    Some(arg) => node.origins.of(*arg),
                    None => Origin::Other,
                };
                updates.extend(descriptor(found, Cause::Descriptor(site.callee, constant(found)), site.at).map(|u| (i, u)));
            }
        }
    }
    let mut changed = false;
    for (i, update) in updates {
        changed |= apply(&mut sums[i], update);
    }
    changed
}

fn apply(sum: &mut Summary, update: Update) -> bool {
    match update {
        Update::Effect(set, cause, at) => sum.add(set, cause, at),
        Update::Fd(k) => {
            let new = sum.fds & (1 << k) == 0;
            sum.fds |= 1 << k;
            new
        }
    }
}

fn constant(o: Origin) -> Option<i128> {
    match o {
        Origin::Const(c) => Some(c),
        _ => None,
    }
}

/// What using a descriptor of this origin means for the function doing it.
fn descriptor(origin: Origin, cause: Cause, at: Loc) -> Option<Update> {
    match origin {
        // A negative descriptor fails in the kernel and reaches nothing.
        Origin::Const(c) if c < 0 => None,
        Origin::Const(0..=2) => Some(Update::Effect(Set::CONSOLE, cause, at)),
        // `settle` decides about results of calls.
        Origin::Opened | Origin::Returned(_) => None,
        Origin::Param(k) if k < MAX_FD_PARAM => Some(Update::Fd(k)),
        _ => Some(Update::Effect(Set::UNKNOWN, cause, at)),
    }
}

/// What a function does itself, and whom it calls.
fn direct<'a>(f: &'a Func, index: &HashMap<&str, usize>, state: &State) -> (Summary, Node<'a>) {
    let mut sum = Summary::default();
    let mut node = Node { origins: Origins::new(f), sites: Vec::new(), returned: Vec::new() };
    // The collector is part of the language: what it does for an allocation
    // (timers, /proc, finalizer calls) is not the program's access.
    if f.name.starts_with(RUNTIME_PREFIX) {
        return (sum, node);
    }
    if let Some(c) = state.clause(&f.name).filter(|c| c.trusted) {
        let at = Loc { file: c.span.file, line: c.span.line, col: c.span.col, inl: 0 };
        sum.add(c.set, Cause::Assumed, at);
        return (sum, node);
    }
    for inst in f.blocks.iter().flat_map(|b| &b.insts) {
        let at = inst.loc;
        match &inst.op {
            Op::Call { name, args } => match index.get(name.as_str()) {
                Some(&callee) => node.sites.push(Site { callee, args, at }),
                None => foreign(&mut sum, name, state, at),
            },
            Op::Syscall { args } => own_syscall(&mut sum, &mut node, args, at),
            Op::CallIndirect { .. } => {
                let how = match state.dyn_calls.contains(&(at.file, at.line, at.col)) {
                    true => "a `dyn` call",
                    false => "a call through a function value",
                };
                sum.add(Set::UNKNOWN, Cause::Own(how.to_string()), at);
            }
            Op::Asm { .. } => {
                sum.add(Set::UNKNOWN, Cause::Own("inline `asm`".to_string()), at);
            }
            Op::MmioLoad { .. } | Op::MmioStore { .. } => {
                sum.add(Set::UNKNOWN, Cause::Own("volatile memory access".to_string()), at);
            }
            _ => {}
        }
    }
    (sum, node)
}

/// A call of a function without a body.
fn foreign(sum: &mut Summary, name: &str, state: &State, at: Loc) {
    let set = state.clause(name).map_or(Set::FFI, |c| c.set);
    sum.add(set, Cause::Own(format!("foreign function `{name}`")), at);
}

fn own_syscall(sum: &mut Summary, node: &mut Node, args: &[Val], at: Loc) {
    let origins = &node.origins;
    let arg = |i: usize| args.get(i).map_or(Origin::Other, |a| origins.of(*a));
    let Origin::Const(nr) = arg(0) else {
        sum.add(Set::UNKNOWN, Cause::Own("a system call with a computed number".to_string()), at);
        return;
    };
    let cause = Cause::Own(format!("system call {nr}"));
    match syscall_table::syscall(nr) {
        Syscall::Reaches(set) => {
            sum.add(set, cause, at);
        }
        Syscall::Mapping => match arg(4) {
            Origin::Const(flags) if flags & syscall_table::MAP_ANONYMOUS != 0 => {}
            Origin::Const(_) => {
                sum.add(Set::FS, cause, at);
            }
            _ => {
                sum.add(Set::UNKNOWN, cause, at);
            }
        },
        Syscall::Descriptor => {
            let fd = arg(1);
            let cause = Cause::Own(format!("system call {nr} on a descriptor"));
            if let Origin::Returned(value) = fd {
                node.returned.push((value, cause, at));
            } else if let Some(update) = descriptor(fd, cause, at) {
                apply(sum, update);
            }
        }
        Syscall::Unlisted => {
            sum.add(Set::UNKNOWN, Cause::Own(format!("system call {nr}, which no resource covers")), at);
        }
    }
}
