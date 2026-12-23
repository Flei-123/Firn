// SPDX-License-Identifier: GPL-2.0-only
//! Register allocation for aarch64. See README.md for the steps.
//!
//! What never gets a register: `secret` values (SPEC §9.2, `SecureZero` has to reach them), every
//! value of an `#[interrupt]` function (its save area relies on x19-x28 never being handed out) and of a function with
//! an `asm` block (the programmer may name any register there).

mod assign;
mod barriers;
mod classes;
mod collector;
mod consts;
mod live;
mod ranges;

use crate::a64fold::Folds;
use crate::fir::{FTy, Func, Op, Val};
use crate::fx::{HashMap, HashSet};
use assign::{Demand, Hint, Register};
use barriers::Barriers;
use classes::{Bank, Classes};
use ranges::block_weight;

pub(crate) use barriers::compute_silent;
pub(crate) use consts::{arith_imm, doubling, fp_imm_text};

/// A constant is worth a register from one use inside a loop on; elsewhere building it costs the same as moving it.
const LOOP_USE: u64 = block_weight(1);

/// Above this many (value, block) pairs the liveness sets cost more than the allocation is worth.
const MAX_LIVENESS_CELLS: usize = 8_000_000;

/// Callee-saved AND written into the collector's state block by `emit_gc_addr`: the only registers that may hold a
/// value while the world can stop.
const SCANNED: [&str; 6] = ["x19", "x20", "x21", "x22", "x23", "x24"];
const UNSCANNED: [&str; 4] = ["x25", "x26", "x27", "x28"];
/// x9-x16 are the emitter's scratch registers and x18 belongs to the platform. The argument registers come last so
/// that they stay free for values that are arguments.
const CALLER_SAVED: [&str; 10] = ["x8", "x17", "x7", "x6", "x5", "x4", "x3", "x2", "x1", "x0"];
/// AAPCS64 keeps the low 64 bits of v8-v15 across a call, all an `f64` needs. d0/d1 and v16-v21 are scratch.
const FLOAT_CALLEE_SAVED: [&str; 8] = ["d8", "d9", "d10", "d11", "d12", "d13", "d14", "d15"];
const FLOAT_CALLER_SAVED: [&str; 10] = ["d22", "d23", "d24", "d25", "d26", "d27", "d28", "d29", "d30", "d31"];

const VECTOR_NAMES: [&str; 18] = [
    "v8", "v9", "v10", "v11", "v12", "v13", "v14", "v15", "v22", "v23", "v24", "v25", "v26", "v27", "v28", "v29", "v30",
    "v31",
];

/// The result of the allocation. Empty means: every value lives in its frame slot.
#[derive(Default)]
pub(crate) struct RaA64 {
    regs: HashMap<Val, &'static str>,
    /// `d` register and whether the value is an `f32` (then it uses the low half)
    fregs: HashMap<Val, (&'static str, bool)>,
    /// `v` register of a `v128`
    vregs: HashMap<Val, &'static str>,
    /// which registers the prologue has to save
    pub saved: Vec<&'static str>,
    pub fsaved: Vec<&'static str>,
    /// per `Op::GcAddr { regs: true }`: registers of `saved` that hold nothing alive there
    safepoints: HashMap<Val, Vec<&'static str>>,
    /// per (block, instruction): registers in which a pointer dies there
    clears: HashMap<(usize, usize), Vec<&'static str>>,
    /// constants one instruction can build, with a register or without
    constants: HashMap<Val, i64>,
}

impl RaA64 {
    pub fn is_empty(&self) -> bool {
        self.regs.is_empty() && self.fregs.is_empty() && self.vregs.is_empty()
    }

    pub fn reg(&self, v: Val) -> Option<&'static str> {
        self.regs.get(&v).copied()
    }

    pub fn freg(&self, v: Val) -> Option<(&'static str, bool)> {
        self.fregs.get(&v).copied()
    }

    pub fn vreg(&self, v: Val) -> Option<&'static str> {
        self.vregs.get(&v).copied()
    }

    /// The constant a value is, if one instruction can build it. It has no slot, and it may have a register.
    pub fn imm(&self, v: Val) -> Option<i64> {
        self.constants.get(&v).copied()
    }

    /// Nothing holds this constant: its definition emits no code.
    pub fn is_rebuilt(&self, v: Val) -> bool {
        self.constants.contains_key(&v) && self.reg(v).is_none() && self.freg(v).is_none()
    }

    /// The registers to overwrite with `xzr` after this instruction.
    pub fn clear_after(&self, bi: usize, ii: usize) -> &[&'static str] {
        self.clears.get(&(bi, ii)).map_or(&[], |v| v.as_slice())
    }

    /// The registers that hold nothing alive at this save point.
    pub fn dead_at(&self, gcaddr: Val) -> &[&'static str] {
        self.safepoints.get(&gcaddr).map_or(&[], |v| v.as_slice())
    }
}

/// May a value of this type live in a general purpose register?
fn integral(t: FTy) -> bool {
    !matches!(t, FTy::F32 | FTy::F64 | FTy::V128 | FTy::Void)
}

fn allocatable(f: &Func) -> bool {
    let cells = f.val_types.len().saturating_mul(f.blocks.len());
    !f.interrupt
        && cells > 0
        && cells <= MAX_LIVENESS_CELLS
        // the analyses index the blocks by id
        && f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i)
        && !f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i.op, Op::Asm { .. })))
}

/// The collector can only run where its runtime or a managed class exists; a shared object may be called by one.
fn collector_possible() -> bool {
    crate::gc::runtime_active() || crate::gc::has_classes() || crate::target::shared()
}

pub(crate) fn allocate(f: &Func, folds: &Folds) -> RaA64 {
    let mut ra = RaA64::default();
    if !allocatable(f) || std::env::var_os("FIRN_A64_RA_OFF").is_some() {
        return ra;
    }
    ra.constants = consts::buildable(f, folds, &crate::usecount::definitions(f));
    let live = live::Live::analyse(f, folds);
    let depth = crate::regalloc::natural_loop_depth(f);
    let ranges = ranges::build(f, &live, &depth, folds, &ra.constants);
    let kept: HashSet<Val> = ra.constants.keys().copied().filter(|&v| ranges.weight[v as usize] >= LOOP_USE).collect();
    let classes =
        classes::build(f, folds, &live, ranges, &depth, |v| bank_of(f, !ra.constants.contains_key(&v) || kept.contains(&v), v));
    let collector = collector_possible();
    let barriers = Barriers::find(f, &live, collector);

    let int = assign_bank(f, &classes, &barriers, |b| b == Bank::Int, &int_registers(barriers.is_leaf()), &depth);
    let float = assign_bank(f, &classes, &barriers, |b| b != Bank::Int, &float_registers(), &depth);
    for (k, c) in classes.list.iter().enumerate() {
        for &m in &c.members {
            if let Some(r) = int[k] {
                ra.regs.insert(m, r);
            }
            match float[k] {
                Some(r) if c.bank == Bank::Vector => drop(ra.vregs.insert(m, vector_name(r))),
                Some(r) => drop(ra.fregs.insert(m, (r, f.val_ty(m) == FTy::F32))),
                None => {}
            }
        }
    }
    ra.saved = in_use(SCANNED.iter().chain(&UNSCANNED), &int);
    ra.fsaved = in_use(FLOAT_CALLEE_SAVED.iter(), &float);
    if collector {
        collector::hide_dead_pointers(f, &live, &classes.list, &int, &mut ra);
    }
    ra
}

/// The 128-bit view of a `d` register.
fn vector_name(d: &'static str) -> &'static str {
    VECTOR_NAMES.iter().find(|v| v[1..] == d[1..]).copied().unwrap_or(d)
}

fn in_use<'a>(pool: impl Iterator<Item = &'a &'static str>, got: &[Option<&'static str>]) -> Vec<&'static str> {
    pool.copied().filter(|r| got.contains(&Some(*r))).collect()
}

fn bank_of(f: &Func, wanted: bool, v: Val) -> Option<Bank> {
    if f.is_secret(v) || !wanted {
        return None;
    }
    match f.val_ty(v) {
        FTy::F32 | FTy::F64 => Some(Bank::Float),
        FTy::V128 => Some(Bank::Vector),
        t => integral(t).then_some(Bank::Int),
    }
}

/// A function that calls nothing has no use for the callee-saved registers before the others are full; with calls the
/// scanned ones come first, because the collector's restriction can then never move a value to the frame.
fn int_registers(leaf: bool) -> Vec<Register> {
    let reg = |callee_saved, scanned| move |name: &&'static str| Register { name: *name, callee_saved, scanned };
    let saved = SCANNED.iter().map(reg(true, true));
    let unscanned = UNSCANNED.iter().map(reg(true, false));
    let free = CALLER_SAVED.iter().map(reg(false, false));
    if leaf {
        free.chain(saved).chain(unscanned).collect()
    } else {
        free.chain(unscanned).chain(saved).collect()
    }
}

fn float_registers() -> Vec<Register> {
    let reg = |callee_saved| move |name: &&'static str| Register { name: *name, callee_saved, scanned: true };
    FLOAT_CALLER_SAVED.iter().map(reg(false)).chain(FLOAT_CALLEE_SAVED.iter().map(reg(true))).collect()
}

fn assign_bank(
    f: &Func,
    classes: &Classes,
    barriers: &Barriers,
    in_bank: impl Fn(Bank) -> bool,
    regs: &[Register],
    depth: &[u32],
) -> Vec<Option<&'static str>> {
    let demand: Vec<Option<Demand>> = classes
        .list
        .iter()
        .map(|c| {
            let (survives_call, survives_collection) = barriers.crossed_by(&c.segs);
            let wide = c.bank == Bank::Vector;
            in_bank(c.bank).then_some(Demand { survives_call, survives_collection, wide })
        })
        .collect();
    let hints = if in_bank(Bank::Int) { fixed_places(f, classes, depth) } else { Vec::new() };
    assign::assign(classes, regs, &demand, &hints)
}

/// Where the calling convention wants a value: parameters, arguments, call results and the return value.
fn fixed_places(f: &Func, classes: &Classes, depth: &[u32]) -> Vec<Hint> {
    let mut hints = Vec::new();
    let mut wish = |v: Val, register: &'static str, weight: u64| {
        if let Some(&class) = classes.of.get(&v) {
            hints.push(Hint { class, register, weight });
        }
    };
    let params: Vec<Val> = (0..f.params.len() as Val).collect();
    let wish_args = |args: &[Val], weight: u64, wish: &mut dyn FnMut(Val, &'static str, u64)| {
        let (spot, _) = crate::codegen_a64::place_args(f, args);
        for (v, r) in args.iter().zip(spot) {
            if let Some(r) = r.filter(|r| r.starts_with('x')) {
                wish(*v, r, weight);
            }
        }
    };
    wish_args(&params, 1, &mut wish);
    for (bi, b) in f.blocks.iter().enumerate() {
        let weight = block_weight(depth[bi]);
        for i in &b.insts {
            if let Op::Call { args, .. } | Op::CallIndirect { args, .. } = &i.op {
                wish_args(args, weight, &mut wish);
                if let Some(d) = i.dst {
                    wish(d, "x0", weight);
                }
            }
        }
        if let crate::fir::Term::Ret(Some(v)) = &b.term {
            wish(*v, "x0", weight);
        }
    }
    hints
}
