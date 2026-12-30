// SPDX-License-Identifier: MPL-2.0
//! Real register allocation: **linear scan with liveness intervals**
//! (Poletto/Sarkar) plus a register aware emission path.
//!
//! Up to round 1 every FIR value got a stack slot of its own; every
//! instruction was `load`-`load`-compute-`store`. This file replaces that:
//!
//!  1. **Liveness analysis** per basic block (backward flow, `live_in`/
//!     `live_out`), and from it ONE interval `[start, end]` per value in a
//!     linear numbering of all instructions.
//!  2. **Cell promotion:** an `alloca` whose pointer never escapes (used only
//!     as the direct address of a `load`/`store`), that is at most 8 bytes
//!     big and that is always accessed at the same width, lives entirely in
//!     a register — `load` becomes a register copy, `store` a register write.
//!     That replaces the phi nodes which FIR does not have, and it brings
//!     exactly those loop counters into registers that `mem2reg` (cells
//!     written only once) cannot promote.
//!  3. **Linear scan** over the intervals sorted by `start`, with an active
//!     list; if the supply does not suffice, the interval with the latest end
//!     and the smallest weight (uses, weighted by loop depth) is spilled to
//!     the stack. It is NOT split: a value lives either in a register for
//!     its whole lifetime or on the stack for its whole lifetime — that way
//!     no reload logic is needed and the allocation is provably behaviour
//!     preserving.
//!
//! **Register choice (System V AMD64):**
//!  * `rax`, `rcx`, `rdx`, `rsi`, `rdi` stay scratch registers and are never
//!    handed out (they are the argument/helper registers of `call`, `syscall`,
//!    `div`, `rep movsb`).
//!  * Handed out are `rbx`, `r12`, `r13`, `r14`, `r15` (callee-saved, saved in
//!    the prologue/epilogue) and `r11` (caller-saved) — `r11` only for
//!    intervals that span no `call`/`syscall`.
//!  * `r10`, `r8`, `r9` are deliberately NOT handed out: they are argument
//!    registers of `call`/`syscall` and could overwrite a value that is still
//!    needed while the argument list is being built.
//!
//! **SPEC §9:** `Op::Select` stays `cmov`, `Op::Barrier` and `Op::SecureZero`
//! are emitted unchanged, and the check "conditional jump depends on a
//! `secret` value" holds on this path just as on the base path.
//!
//! Since round 43 this path can handle **more than six parameters or
//! arguments** too (System V: from the seventh one on via the stack). Before that
//! every function containing such a call fell back to the base path — in the
//! tokenizer measurement run those were `main`, `tok_emit`, `sink_flush_chars`,
//! `sink_end`, `out_error_list` and `out_word`, together a quarter of all
//! instructions executed.
//!
//! The emission path stays **guarded**: constructs that it does not handle
//! completely (`#[interrupt]`, unknown block numbering …) make `emit_func_ra` return
//! `None`, so that `codegen_x86.rs` falls back to the base path that has
//! proven itself.

use crate::codegen_x86::{block_label, label, size_word, Emitter, Frame, ARG_REGS};
use crate::fir::{BinOp, Block, BlockId, CmpOp, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;

mod nocode;

mod address;
mod block_order;
mod cells;
mod checked_load_op;
mod checked_mul;
mod checked_ops;
mod cmp_branch;
mod context;
mod div_const;
mod driver;
mod emit_bin;
mod emit_block;
mod emit_func;
mod emit_inst;
mod frame;
mod inline_asm;
mod intervals;
mod linear_scan;
mod liveness;
mod load_op;
mod loops;
mod moves;
mod op_class;
mod peephole;
mod platform_ops;
mod regs;
mod result;
mod shift;
mod test_fuse;
#[cfg(test)]
mod tests;

pub(crate) use address::*;
use block_order::*;
pub(crate) use cells::*;
use checked_ops::*;
use cmp_branch::*;
use context::*;
use div_const::*;
pub(crate) use driver::*;
use emit_bin::*;
use emit_block::*;
use emit_func::*;
use emit_inst::*;
use frame::*;
use inline_asm::*;
use intervals::*;
pub(crate) use linear_scan::*;
pub(crate) use liveness::*;
pub(crate) use loops::*;
use checked_load_op::{fold_checked_load, fold_checked_loads};
use load_op::*;
use moves::*;
pub(crate) use op_class::*;
use peephole::*;
use shift::*;
use test_fuse::*;
pub(crate) use platform_ops::*;
pub(crate) use regs::*;
pub(crate) use result::*;

/// Place of a value after the allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loc {
    /// fixed machine register (64-bit name)
    Reg(&'static str),
    /// stack slot: address = `rbp - off`
    Slot(u64),
}
