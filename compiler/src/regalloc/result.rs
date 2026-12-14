// SPDX-License-Identifier: MPL-2.0
//! Allocation result (`Alloc`) and its statistics.

use super::*;

/// Result of the register allocation of a function.
pub struct Alloc {
    pub(super) locs: Vec<Loc>,
    /// load results that read their value directly from the cell register
    /// (cell alias, round 40): val -> cell register
    pub(super) alias: HashMap<Val, &'static str>,
    /// val -> the promoted cell it was loaded from
    pub(super) alias_src: HashMap<Val, Val>,
    /// Constants that may appear as an immediate operand at EVERY one of their
    /// use sites: they need neither a register nor a slot.
    pub(super) imms: HashMap<Val, i64>,
    /// `alloca` values with a fixed frame offset (addressing without a detour).
    pub(super) frame_addr: HashMap<Val, u64>,
    /// ROUND TEMPO 6: floating-point constants that are read as a MEMORY OPERAND from
    /// `.rodata`. They need neither a register nor a slot.
    pub(super) fconst: HashMap<Val, (String, bool)>,
    /// promoted `alloca` cells: pointer value -> register
    pub(super) cells: HashMap<Val, &'static str>,
    /// access width per promoted cell
    pub(super) cell_ty: HashMap<Val, FTy>,
    /// callee-saved registers used and their save slot
    pub(super) saved: Vec<(&'static str, u64)>,
    /// ROUND TEMPO 12: per call (block, instruction) the values that live in a
    /// caller-saved register across it and are therefore stored directly before it
    /// and restored directly after it: (register, slot, type).
    pub(super) call_saves: HashMap<(usize, usize), Vec<(&'static str, u64, FTy)>>,
    pub(super) frame: Frame,
    /// Round 87: why did the values that got no register not get one? Only
    /// filled when `FIRN_RA_STATS` is set -- the counting costs nothing, but
    /// the exact crossings do, and nobody should pay for them in a normal
    /// build.
    pub(super) stats: Option<RaStats>,
    /// ROUND TK2: the value slots are the first `value_slots` slots of the
    /// frame (offsets 8..=value_slots*8) -- the bound the register descriptor
    /// pass tells value slots from `alloca` places by. Without compaction:
    /// one per value.
    pub(super) value_slots: usize,
}

/// ROUND 87 -- the cause distribution behind the one number "spilled".
///
/// `docs/BENCHMARKS.md` said "spills more than half the values" and left it
/// at that. Half of what, and WHY, decides what has to be built. These are
/// the four possible answers, and they are counted separately:
///
///   * `no_interval` -- the value is never touched. Dead code that no pass
///     removed. It has a slot and never sees it; that is not a spill.
///   * `secret` -- must stay in memory, SPEC 9.2. Not a spill either.
///   * `lost_call` -- the interval crosses a call, so only the five
///     callee-saved registers were possible, and all five were taken.
///   * `lost_plain` -- crosses no call, and all twelve were taken anyway.
///   * `evicted` -- had a register and lost it to a heavier interval.
///
/// `cross_call` against `cross_call_exact` is the finding of the round: how
/// many of the intervals that the allocator BELIEVES cross a call really do.
#[derive(Default, Clone, Copy)]
pub(crate) struct RaStats {
    pub ivs: usize,
    pub cross_call: usize,
    pub cross_call_exact: usize,
    pub no_interval: usize,
    pub secret: usize,
    pub lost_call: usize,
    pub lost_plain: usize,
    pub evicted: usize,
    pub cells_lost: usize,
    pub cell_ivs: usize,
    pub max_live: usize,
}

impl Alloc {
    /// Place of a value. The only query interface of the code generator.
    pub fn loc(&self, v: Val) -> Loc {
        self.locs.get(v as usize).copied().unwrap_or(Loc::Slot(0))
    }
    /// Place of a value as a SOURCE: a load result with a cell alias lies
    /// nowhere, its value is in the cell register. For TARGETS `loc()` holds.
    pub fn place(&self, v: Val) -> Loc {
        if let Some(r) = self.alias.get(&v) {
            return Loc::Reg(r);
        }
        self.loc(v)
    }
    /// Immediate operand of a value, if it is suitable as one.
    pub(super) fn imm(&self, v: Val) -> Option<i64> {
        self.imms.get(&v).copied()
    }
    /// Register of a promoted `alloca` cell, if there is one.
    pub(super) fn cell(&self, addr: Val) -> Option<(&'static str, FTy)> {
        match (self.cells.get(&addr), self.cell_ty.get(&addr)) {
            (Some(r), Some(t)) => Some((*r, *t)),
            _ => None,
        }
    }
}

// ------------------------------------------------------------ Frame layout ---
