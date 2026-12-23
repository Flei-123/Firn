// SPDX-License-Identifier: GPL-2.0-only
//! Positions that forbid registers: calls and system calls overwrite the caller-saved ones, and points where the
//! world may stop forbid the registers the collector does not read.

use super::live::Live;
use super::ranges::{reads_at, writes_at, Seg};
use crate::fir::{Func, Module, Op};
use crate::fx::{HashMap, HashSet};
use crate::simd::SimdKind;

/// Operations the emitter writes as straight code with the scratch registers x9-x16 only (and never as a call or a
/// safepoint). Whitelist: anything else (calls, system calls, `GcAddr`, atomics, threads, `CopyMem`, MMIO, inline
/// assembler) is a barrier.
fn plain_op(op: &Op) -> bool {
    matches!(
        op,
        Op::Const(_)
            | Op::Bin(..)
            | Op::BinWrapSat { .. }
            | Op::Cmp { .. }
            | Op::Un(..)
            | Op::Cast { .. }
            | Op::CheckedBin { .. }
            | Op::CheckedDiv { .. }
            | Op::CheckedCast { .. }
            | Op::CheckedIdx { .. }
            | Op::CheckedIdxV { .. }
            | Op::Alloca { .. }
            | Op::Load { .. }
            | Op::Store { .. }
            | Op::PtrAdd { .. }
            | Op::Select { .. }
            | Op::GlobalAddr { .. }
            | Op::Copy { .. }
            | Op::MemCopy { .. }
    ) || matches!(op, Op::Simd { kind, .. } if !uses_fixed_registers(*kind))
}

/// Vector operations written out in the general registers x0-x7 and x17.
fn uses_fixed_registers(kind: SimdKind) -> bool {
    matches!(kind, SimdKind::Sha256Rnds2 | SimdKind::Sha256Msg2 | SimdKind::CpuFeatures)
}

thread_local! {
    /// The functions of the module that can never reach a safepoint: plain operations and calls of such functions only.
    static SILENT: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::new(HashSet::default());
}

/// Greatest fixed point over the call graph. A silent function saves what it uses of x19-x28 and nothing in it can
/// stop the world, so a caller may keep a pointer in x25-x28 across a call of it although the collector reads only
/// x19-x24 at a save point.
pub(crate) fn compute_silent(m: &Module) {
    let mut calls: HashMap<&str, Vec<&str>> = HashMap::default();
    for f in m.funcs.iter().filter(|f| !f.interrupt) {
        if let Some(callees) = plain_callees(f) {
            calls.insert(f.name.as_str(), callees);
        }
    }
    loop {
        let out: Vec<&str> =
            calls.iter().filter(|(_, cs)| cs.iter().any(|c| !calls.contains_key(c))).map(|(n, _)| *n).collect();
        if out.is_empty() {
            break;
        }
        for n in out {
            calls.remove(n);
        }
    }
    SILENT.with(|s| *s.borrow_mut() = calls.keys().map(|n| n.to_string()).collect());
}

fn plain_callees(f: &Func) -> Option<Vec<&str>> {
    let mut callees = Vec::new();
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        match &i.op {
            Op::Call { name, .. } => callees.push(name.as_str()),
            op if plain_op(op) => {}
            _ => return None,
        }
    }
    Some(callees)
}

struct Barrier {
    pos: usize,
    /// Arguments are moved in parallel before the call and the result arrives after it, so both may sit in
    /// caller-saved registers. Every other barrier reads its operands one by one while it already writes x0-x8.
    call: bool,
    stops_world: bool,
}

pub(super) struct Barriers {
    /// sorted by position
    list: Vec<Barrier>,
}

impl Barriers {
    pub(super) fn find(f: &Func, live: &Live, collector: bool) -> Barriers {
        let mut list = Vec::new();
        SILENT.with(|silent| {
            let silent = silent.borrow();
            for (bi, b) in f.blocks.iter().enumerate() {
                for (ii, i) in b.insts.iter().enumerate().filter(|(_, i)| !plain_op(&i.op)) {
                    let quiet = matches!(&i.op, Op::Call { name, .. } if silent.contains(name.as_str()));
                    list.push(Barrier {
                        pos: live.position(bi, ii),
                        call: matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. }),
                        stops_world: collector && !quiet,
                    });
                }
            }
        });
        list.sort_unstable_by_key(|b| b.pos);
        Barriers { list }
    }

    pub(super) fn is_leaf(&self) -> bool {
        self.list.is_empty()
    }

    /// (needs a callee-saved register, needs a register the collector reads)
    pub(super) fn crossed_by(&self, segs: &[Seg]) -> (bool, bool) {
        let (mut cross, mut world) = (false, false);
        for &(lo, hi) in segs {
            let first = self.list.partition_point(|b| writes_at(b.pos) < lo);
            for b in self.list[first..].iter().take_while(|b| reads_at(b.pos) <= hi) {
                let survives = lo <= reads_at(b.pos) && writes_at(b.pos) <= hi;
                if survives || !b.call {
                    cross = true;
                    world |= b.stops_world;
                }
            }
            if world {
                break;
            }
        }
        (cross, world)
    }
}
