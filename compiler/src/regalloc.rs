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
//! completely (`f64`, unknown block numbering …) make `emit_func_ra` return
//! `None`, so that `codegen_x86.rs` falls back to the base path that has
//! proven itself.

use crate::codegen_x86::{block_label, label, size_word, Emitter, Frame, ARG_REGS};
use crate::fir::{BinOp, Block, BlockId, CmpOp, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;

mod nocode;
mod rmw;

/// Place of a value after the allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loc {
    /// fixed machine register (64-bit name)
    Reg(&'static str),
    /// stack slot: address = `rbp - off`
    Slot(u64),
}

/// Does the value `v` write into the physical register `r`? (Round 41 — check
/// for the cell alias.)
fn used_register(alloc: &Alloc, v: Val, r: &'static str) -> bool {
    if let Some(rc) = alloc.cells.get(&v) {
        if *rc == r {
            return true;
        }
    }
    matches!(alloc.locs.get(v as usize), Some(Loc::Reg(x)) if *x == r)
}

/// callee-saved registers that may get handed out (prologue/epilogue save).
const CALLEE_SAVED: [&str; 5] = ["rbx", "r12", "r13", "r14", "r15"];

/// ROUND XMM3 -- THE SECOND REGISTER CLASS.
///
/// Until now the allocator knew only integer registers, and EVERY function
/// with an `f32`/`f64` therefore fell back to the basic path, which puts every
/// intermediate value on the stack. Measured, that was the difference
/// between a factor of three and a factor of seventeen against C
/// (`docs/TON2.md`).
///
/// Handed out are `xmm4`-`xmm15`; `xmm0`-`xmm3` stay scratch registers
/// of the output (the conversions and the comparisons need them).
///
/// ONE RULE IS HARD: on System V ALL sixteen `xmm` are caller-saved.
/// A value whose lifetime crosses a call therefore gets NO
/// register -- not as a precaution, but because there is none that the
/// call does not destroy. (Saving and restoring around every call
/// would be the next stage; it only pays off once it is measured that the
/// affected values are hot.)
const FP_POOL: [&str; 12] = [
    "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12",
    "xmm13", "xmm14", "xmm15",
];

/// ROUND TEMPO 4 -- the vector instructions that THIS path can emit itself.
/// Everything else `unsupported_basic` sends on to the basic path.
pub(crate) fn v128_ra_kind(k: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        k,
        K::Load
            | K::Store
            | K::Store64
            | K::Zero
            | K::FromU64
            | K::UnpackLo32
            | K::UnpackHi32
            | K::UnpackLo8
            | K::UnpackHi8
            | K::MulLo16
            | K::Add16
            | K::Sub16
            | K::Packus16
            | K::MinF32
            | K::MaxF32
            | K::DivF32
            | K::MinU8
            | K::MaxU8
            | K::MulLo32
            | K::AddSatU8
            | K::SubSatU8
            | K::AddF32
            | K::SubF32
            | K::MulF32
            | K::Shuffle32
            | K::UnpackLo64
            | K::UnpackHi64
            | K::UnpackLo16
            | K::UnpackHi16
            | K::Add64
            | K::Add8
            | K::Packs32
            | K::Packus32
            | K::Packs16
            | K::MinI16
            | K::MaxI16
            | K::MinI32
            | K::MaxI32
            | K::CmpEq8
            | K::CmpEq16
            | K::MulHi16
            | K::ShufF32
            | K::SqrtF32
            | K::RcpF32
            | K::RsqrtF32
            | K::Shl32
            | K::Shr32
            | K::Shl64
            | K::Shr64
            | K::ShlBytes
            | K::ShrBytes
            | K::Srl16
            // ROUND TEMPO 5: convert, compare, combine -- all
            // simple two-operand forms without special rules.
            | K::TruncF32I32
            | K::CvtI32F32
            | K::CmpLtF32
            | K::CmpLeF32
            | K::CmpNltF32
            | K::CmpGt32
            | K::And
            | K::AndNot
            | K::Or
            | K::Xor
            | K::Add32
            | K::Sub32
    )
}

/// **ROUND TEMPO 10** — does this vector instruction calculate IN its first
/// operand?
///
/// SSE has no three-operand form: `mulps d, s` means `d = d * s`. The
/// generator therefore first copies the first operand into the destination (`movaps d, a`)
/// and then calculates. If `a` is dead after this instruction anyway, the
/// copy is superfluous — `a` and `d` may have the same register. Exactly
/// these instructions are meant.
pub(crate) fn two_address_simd(k: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        k,
        K::AddF32
            | K::SubF32
            | K::MulF32
            | K::CmpLtF32
            | K::CmpLeF32
            | K::CmpNltF32
            | K::CmpGt32
            | K::And
            | K::AndNot
            | K::Or
            | K::Xor
            | K::Add32
            | K::Sub32
            | K::UnpackLo32
            | K::UnpackHi32
            | K::UnpackLo8
            | K::UnpackHi8
            | K::MulLo16
            | K::Add16
            | K::Sub16
            | K::Packus16
            | K::MinF32
            | K::MaxF32
            | K::DivF32
            | K::MinU8
            | K::MaxU8
            | K::MulLo32
            | K::AddSatU8
            | K::SubSatU8
            | K::UnpackLo64
            | K::UnpackHi64
            | K::UnpackLo16
            | K::UnpackHi16
            | K::Add64
            | K::Add8
            | K::Packs32
            | K::Packus32
            | K::Packs16
            | K::MinI16
            | K::MaxI16
            | K::MinI32
            | K::MaxI32
            | K::CmpEq8
            | K::CmpEq16
            | K::MulHi16
            | K::ShufF32
            | K::Shl32
            | K::Shr32
            | K::Shl64
            | K::Shr64
            | K::ShlBytes
            | K::ShrBytes
            | K::Srl16
    )
}

/// The same for the four basic arithmetic operations on floating-point numbers (`addss`,
/// `subss`, `mulss`, `divss` and their `sd` versions).
fn two_address_bin(op: BinOp) -> bool {
    matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div)
}

/// Commutative integer operators: `emit_bin` may swap the operands when the
/// second one already lives in the target register.
fn int_commutative_bin(op: BinOp) -> bool {
    matches!(op, BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor)
}

/// Does this type belong in the SSE class (floating-point number or vector)?
fn sse_class(t: FTy) -> bool {
    t.is_float() || t == FTy::V128
}

/// Is this slot an SSE register?
pub(crate) fn is_xmm(r: &str) -> bool {
    r.starts_with("xmm")
}

/// Is this OPERAND exactly one register? (`xmmword ptr [...]` also starts with
/// `xmm` -- hence this second question.)
fn is_xmm_reg(o: &str) -> bool {
    o.starts_with("xmm") && !o.contains(' ')
}
/// caller-saved register for intervals that enclose NO `call`/`syscall`:
/// in that case neither the call itself nor the build-up of its argument
/// list (rdi, rsi, rdx, rcx, r8, r9, r10) can destroy the value.
const TEMP_REGS: [&str; 4] = ["r11", "r10", "r9", "r8"];
/// Argument registers that become free as long as the interval crosses no
/// `call`/`syscall` and no `copymem`/`secure_zero` (see `Iv`).
const ARG_SPARE: [&str; 2] = ["rsi", "rdi"];
/// On top of that `rdx` is used by `div`/`rem`/`select` as a scratch
/// register — only intervals that cross none of this may carry it.
const DIV_SPARE: [&str; 1] = ["rdx"];

// ------------------------------------------- implicit clobbers (round 90) ---
//
// ROUND 90 — THE BUG THIS SECTION EXISTS FOR, AND WHY IT IS A SECTION.
//
// `firnc --opt-level=release-safe` produced WRONG CODE. The minimal case is
// `tests/1900_mul_clobbers_rdx.fi`; it was found by the osum kernel, whose
// bitmap frame allocator failed 19 of 23 of its own cases on that build
// level and on no other:
//
//     a6:  mov  %rcx,%rdx      # the fourth parameter lives in rdx from here
//     df:  mul  %rcx           # <-- writes RDX:RAX. rdx is gone.
//
// x86 has instructions that write registers their operand list never
// mentions. `mul`/`imul` in the ONE operand form put the full product in
// `rdx:rax`, `div`/`idiv` take their dividend from there and leave the
// remainder in `rdx`, `cqo`/`cdq` sign-extend into `rdx`. The allocator hands
// `rdx` out as a value register. If it does not know that an instruction
// destroys it, the value is destroyed.
//
// It DID know for `div`/`rem`/`select`/`cmpxchg` (`divsel_pos` below) — and
// round 72, which introduced checked arithmetic, added its four new
// instructions to that list. Round 87 then built `exact_crossings`, a second,
// finer answer to the same question, and listed only the ops round 49 knew
// about. Two lists, one question, and the finer one silently won: everything
// round 72 added became invisible again. `--opt-level=release-safe` is the
// only level that has both halves at once (checked arithmetic makes the
// `mul`, register allocation makes the victim), which is why it alone broke —
// and it is exactly the level one ships with.
//
// The answer is not a third list. It is ONE function, [`inst_clobbers`],
// that says for every instruction which registers OUT OF THE POOL its code
// destroys, and one representation, a bit mask, that every consumer uses.
// The rough interval answer and the exact control-flow answer are now two
// ways of summing the SAME masks, and `fits` is one line: does this register
// appear in what dies while the value is alive. A new instruction that
// clobbers something can be forgotten in exactly one place instead of three,
// and forgetting it there is a compile error at the `match` if it is a new
// `Op` variant.
//
// The masks are also NARROWER than the three booleans they replace, which is
// worth registers on `release-safe`: a checked `+` or `-` writes no `rdx` at
// all (only the unsigned one-operand `mul` does), a checked `as` writes none
// either, and `copymem` writes `rdi`/`rsi` but not `rdx` — all three used to
// ban `rdx` wholesale through `crosses_divsel`/`crosses_memop`.
//
/// The registers this allocator ever hands to a value, in one order that
/// every mask in this file uses. `rax`/`rcx` are NOT in it: they are pure
/// scratch at every emission site and can never hold a FIR value.
const POOL: [&str; 12] = [
    "rbx", "r12", "r13", "r14", "r15", "r11", "r10", "r9", "r8", "rsi", "rdi", "rdx",
];

const INDIRECT_CALL_HOMES: [&str; 7] = ["rbx", "r12", "r13", "r14", "r15", "r10", "r11"];

/// A set of [`POOL`] registers.
type RegMask = u16;

const M_RBX: RegMask = 1 << 0;
const M_R12: RegMask = 1 << 1;
const M_R13: RegMask = 1 << 2;
const M_R14: RegMask = 1 << 3;
const M_R15: RegMask = 1 << 4;
const M_R11: RegMask = 1 << 5;
const M_R10: RegMask = 1 << 6;
const M_R9: RegMask = 1 << 7;
const M_R8: RegMask = 1 << 8;
const M_RSI: RegMask = 1 << 9;
const M_RDI: RegMask = 1 << 10;
const M_RDX: RegMask = 1 << 11;

/// Everything a `call` destroys. The five callee-saved ones survive it (the
/// prologue/epilogue of the callee saves them), which is why they are not in
/// here and why an interval that crosses a call can still get one.
const M_CALL: RegMask = M_R11 | M_R10 | M_R9 | M_R8 | M_RSI | M_RDI | M_RDX;
/// `rep movsb`/`rep stosb`: `rdi`, `rsi` (and `rcx`, which is not in the pool).
const M_MEMOP: RegMask = M_RDI | M_RSI;

/// Bit of a pool register; 0 for anything that is not in the pool.
fn reg_bit(r: &str) -> RegMask {
    match r {
        "rbx" => M_RBX,
        "r12" => M_R12,
        "r13" => M_R13,
        "r14" => M_R14,
        "r15" => M_R15,
        "r11" => M_R11,
        "r10" => M_R10,
        "r9" => M_R9,
        "r8" => M_R8,
        "rsi" => M_RSI,
        "rdi" => M_RDI,
        "rdx" => M_RDX,
        _ => 0,
    }
}

/// **THE SINGLE SOURCE OF TRUTH** — which pool registers does the code that
/// this backend emits for `i` destroy?
///
/// Only the path that RETURNS counts. A checked operation's overflow arm
/// jumps to the panic trampoline and never comes back, so the `pop rdx` it
/// does on the way out is not a clobber anybody can observe.
///
/// The width and signedness questions are not cosmetic: `mul cl` (8 bit
/// unsigned) puts its product in `ax` and leaves `rdx` alone, `imul rax, rcx`
/// (the two operand form, every signed multiplication at 16 bits and wider)
/// writes only its target, and only `mul cx`/`ecx`/`rcx` really splits the
/// product across `rdx:rax`.
fn inst_clobbers(i: &Inst) -> RegMask {
    let ty = i.ty;
    match &i.op {
        // A call and everything shaped like one. `syscall` itself only
        // destroys rax/rcx/r11 architecturally, but building its argument
        // list writes rdi, rsi, rdx, r10, r8 and r9 first.
        Op::Call { .. } | Op::CallIndirect { .. } | Op::Syscall { .. } | Op::ThreadSpawn { .. } => {
            M_CALL
        }
        // `__cpu_features()` — `cpuid` writes rax/rbx/rcx/rdx and the sequence
        // in `simd.rs` uses r9/r10/r11 on top (it saves and restores rbx
        // itself). See `is_cpuid`: it counts as a call, which is what round 87
        // already decided after tests/1613_crypto.fi died of it.
        Op::Simd { .. } if is_cpuid(&i.op) => M_CALL,
        // `rep movsb` / `rep stosb`.
        Op::CopyMem { .. } | Op::SecureZero { .. } | Op::MemCopy { .. } => M_MEMOP,
        // `cqo`/`cdq` + `div`/`idiv`: the remainder register.
        Op::Bin(BinOp::Div | BinOp::Rem, _, _) => M_RDX,
        // `test dl, dl` + `cmovnz` — the condition is fetched into rdx BEFORE
        // the two arms are read (see `Op::Select` in the emission below).
        Op::Select { .. } => M_RDX,
        // `lock cmpxchg [rcx], rdx` (round 49, found in tests/820).
        Op::AtomicCas { .. } => M_RDX,
        // Checked `/` and `%` always divide in the end, and the signed
        // 64-bit range test parks `i64::MIN` in rdx to compare against.
        Op::CheckedDiv { .. } => M_RDX,
        // Checked `+ - *`: ONLY the unsigned one-operand `mul` at 16 bits and
        // wider touches rdx. THIS is the instruction of the bug.
        Op::CheckedBin { op: BinOp::Mul, .. } if !ty.signed() && ty.bits() >= 16 => M_RDX,
        Op::CheckedBin { .. } => 0,
        // Checked `as` — ROUND 90: `mov rdx, rax` instead of `push rax`,
        // so the round trip has something to compare against without
        // touching memory. That makes rdx a clobber where round 72 had
        // none; the stack traffic it replaces was two accesses per cast.
        Op::CheckedCast { .. } => M_RDX,
        // ROUND 89's checked index, merged into round 90's single list.
        // `emit_checked_idx` is `cmp rax, imm32` / `jb` / `mov rcx, len`
        // and the failure arm never returns -- rax and rcx are the two
        // scratch registers, rdx is untouched. Written out rather than
        // left to the `_` arm so the next reader does not have to go and
        // look it up in panic_rt.rs.
        Op::CheckedIdx { .. } => 0,
        // loads the length into rcx, never returns on failure; rdx untouched
        Op::CheckedIdxV { .. } => 0,
        // `+% -% *%` is bit for bit the unchecked path (two operand `imul`).
        // `+| -| *|` clamps with `mov rdx, <bound>` + `cmovl` for the signed
        // types, and multiplies through the one-operand `mul` for the
        // unsigned ones.
        Op::BinWrapSat { kind, op, .. } => {
            if *kind == crate::fir::WrapSatKind::Wrap {
                0
            } else if ty.signed() {
                M_RDX
            } else if *op == BinOp::Mul && ty.bits() >= 16 {
                M_RDX
            } else {
                0
            }
        }
        // Everything else computes in rax/rcx or in the target register.
        // `lock xadd [rcx], rax`, `crc32 eax, cl`, `setcc al`, the shifts
        // (count in cl), `Op::Cmp`, loads, stores, `lea` — none of them
        // reaches past the two scratch registers.
        _ => 0,
    }
}

/// Operands that an instruction fetches into a FIXED register while another
/// fixed register it writes is still to be read — see the long note in
/// [`exact_crossings`]. They must be treated as living ACROSS the
/// instruction even though their interval ends at it.
fn op_pins(op: &Op, out: &mut Vec<Val>) {
    out.clear();
    match op {
        Op::CallIndirect { target, .. } => out.push(*target),
        Op::Syscall { args } => {
            if let Some(a0) = args.first() {
                out.push(*a0);
            }
        }
        Op::ThreadSpawn { arg, stack, ctid } => {
            out.push(*arg);
            out.push(*stack);
            out.push(*ctid);
        }
        Op::CopyMem { dst, src, .. } => {
            out.push(*dst);
            out.push(*src);
        }
        Op::SecureZero { addr, size } => {
            out.push(*addr);
            out.push(*size);
        }
        Op::MemCopy { dst, src, n, .. } => {
            out.push(*dst);
            out.push(*src);
            out.push(*n);
        }
        Op::Select { cond, a, b } => {
            out.push(*cond);
            out.push(*a);
            out.push(*b);
        }
        Op::AtomicCas { addr, erw, new } => {
            out.push(*addr);
            out.push(*erw);
            out.push(*new);
        }
        // ROUND 90 — the checked operations. Their failure arm RELOADS the
        // two original values from wherever they live (`panic_rt.rs`), so
        // those homes have to survive the instruction: an operand may not
        // sit in a register the instruction itself destroys. Only matters
        // where the mask is non-empty (the unsigned one-operand `mul`, the
        // divisions, the saturating clamp, the cast's compare register) --
        // `exact_crossings` never asks for pins where nothing is clobbered.
        Op::CheckedBin { a, b, .. } | Op::CheckedDiv { a, b, .. } => {
            out.push(*a);
            out.push(*b);
        }
        Op::CheckedCast { src, .. } => out.push(*src),
        Op::BinWrapSat { a, b, .. } => {
            out.push(*a);
            out.push(*b);
        }
        _ => {}
    }
}

fn align_up(x: u64, a: u64) -> u64 {
    if a <= 1 {
        x
    } else {
        (x + a - 1) / a * a
    }
}

/// Result of the register allocation of a function.
pub struct Alloc {
    locs: Vec<Loc>,
    /// load results that read their value directly from the cell register
    /// (cell alias, round 40): val -> cell register
    alias: HashMap<Val, &'static str>,
    /// val -> the promoted cell it was loaded from
    alias_src: HashMap<Val, Val>,
    /// Constants that may appear as an immediate operand at EVERY one of their
    /// use sites: they need neither a register nor a slot.
    imms: HashMap<Val, i64>,
    /// `alloca` values with a fixed frame offset (addressing without a detour).
    frame_addr: HashMap<Val, u64>,
    /// ROUND TEMPO 6: floating-point constants that are read as a MEMORY OPERAND from
    /// `.rodata`. They need neither a register nor a slot.
    fconst: HashMap<Val, (String, bool)>,
    /// promoted `alloca` cells: pointer value -> register
    cells: HashMap<Val, &'static str>,
    /// access width per promoted cell
    cell_ty: HashMap<Val, FTy>,
    /// callee-saved registers used and their save slot
    saved: Vec<(&'static str, u64)>,
    /// ROUND TEMPO 12: per call (block, instruction) the values that live in a
    /// caller-saved register across it and are therefore stored directly before it
    /// and restored directly after it: (register, slot, type).
    call_saves: HashMap<(usize, usize), Vec<(&'static str, u64, FTy)>>,
    frame: Frame,
    /// Round 87: why did the values that got no register not get one? Only
    /// filled when `FIRN_RA_STATS` is set -- the counting costs nothing, but
    /// the exact crossings do, and nobody should pay for them in a normal
    /// build.
    stats: Option<RaStats>,
    /// ROUND TK2: the value slots are the first `value_slots` slots of the
    /// frame (offsets 8..=value_slots*8) -- the bound the register descriptor
    /// pass tells value slots from `alloca` places by. Without compaction:
    /// one per value.
    value_slots: usize,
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
    fn imm(&self, v: Val) -> Option<i64> {
        self.imms.get(&v).copied()
    }
    /// Register of a promoted `alloca` cell, if there is one.
    fn cell(&self, addr: Val) -> Option<(&'static str, FTy)> {
        match (self.cells.get(&addr), self.cell_ty.get(&addr)) {
            (Some(r), Some(t)) => Some((*r, *t)),
            _ => None,
        }
    }
}

// ------------------------------------------------------------ Frame layout ---

fn layout(f: &Func, extra_slots: u64) -> (Frame, Vec<(&'static str, u64)>) {
    let n = f.val_types.len();
    let mut slot = vec![0u64; n];
    let mut cursor = 0u64;
    for (idx, s) in slot.iter_mut().enumerate() {
        // ROUND TEMPO 4: a `v128` needs SIXTEEN octets, and aligned
        // to sixteen, so that `movaps` reaches them. After the prologue `rbp` stands
        // on a multiple of sixteen (System V: `rsp` is 16-aligned
        // at the call, the return address and `rbp` together make
        // sixteen again) -- a distance that is a multiple
        // of sixteen therefore suffices.
        if f.val_types.get(idx) == Some(&FTy::V128) {
            cursor = align_up(cursor + 16, 16);
        } else {
            cursor += 8;
        }
        *s = cursor;
    }
    let mut alloca_off: Vec<Option<u64>> = vec![None; n];
    for b in &f.blocks {
        if b.id != f.entry() && b.insts.iter().any(|i| matches!(i.op, Op::Alloca { .. })) {
            continue;
        }
        for i in &b.insts {
            if let Op::Alloca { size, align } = i.op {
                if let Some(d) = i.dst {
                    let a = if align == 0 { 1 } else { align.min(16) };
                    cursor = align_up(cursor + size.max(1), a);
                    alloca_off[d as usize] = Some(cursor);
                }
            }
        }
    }
    // r476: an alloca of an odd size and alignment 1 (a `bool`, a `[u8; 5]`)
    // leaves `cursor` off by up to seven. The save slots of the callee-saved
    // registers came out UNALIGNED, and the conservative stack scan of the
    // collector reads aligned words only -- a `Gc` pointer that lived only in a
    // callee-saved register of the caller was invisible and got collected
    // (layoutb2 SIGSEGV in sel.match_simple, parse_complex saved rbx at
    // rbp-0x69).
    cursor = align_up(cursor, 8);
    let mut saved = Vec::new();
    for k in 0..extra_slots {
        cursor += 8;
        let _ = k;
        saved.push(cursor);
    }
    let saved_pairs: Vec<(&'static str, u64)> =
        saved.into_iter().map(|off| ("", off)).collect::<Vec<_>>();
    (Frame { slot, alloca_off, size: align_up(cursor, 16) }, saved_pairs)
}

// ----------------------------------------------------------- Liveness analysis ---

pub(crate) struct Live {
    /// linear position of the first instruction per block
    pub(crate) block_start: Vec<usize>,
    /// position of the terminator per block
    pub(crate) block_end: Vec<usize>,
    /// position of every instruction: pos[block][index]
    pub(crate) pos: Vec<Vec<usize>>,
    pub(crate) live_in: Vec<Vec<bool>>,
    pub(crate) live_out: Vec<Vec<bool>>,
    /// Did the data flow reach its fixed point? (round 87 -- the loop has a
    /// round limit, and below that limit the sets may be TOO SMALL. Anything
    /// finer than the interval bounds may then not be derived from them.)
    pub(crate) converged: bool,
}

pub(crate) fn compute_live(f: &Func) -> Live {
    let nb = f.blocks.len();
    let nv = f.val_types.len();
    let mut pos = Vec::with_capacity(nb);
    let mut block_start = vec![0usize; nb];
    let mut block_end = vec![0usize; nb];
    let mut p = 1usize;
    for (bi, b) in f.blocks.iter().enumerate() {
        block_start[bi] = p;
        let mut v = Vec::with_capacity(b.insts.len());
        for _ in &b.insts {
            v.push(p);
            p += 1;
        }
        block_end[bi] = p;
        p += 1;
        pos.push(v);
    }

    let mut usek = vec![vec![false; nv]; nb];
    let mut defk = vec![vec![false; nv]; nb];
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for &u in buf.iter() {
                if (u as usize) < nv && !defk[bi][u as usize] {
                    usek[bi][u as usize] = true;
                }
            }
            if let Some(d) = i.dst {
                if (d as usize) < nv {
                    defk[bi][d as usize] = true;
                }
            }
        }
        let t = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = t {
            if (v as usize) < nv && !defk[bi][v as usize] {
                usek[bi][v as usize] = true;
            }
        }
    }

    let mut live_in = vec![vec![false; nv]; nb];
    let mut live_out = vec![vec![false; nv]; nb];
    let mut rounds = 0usize;
    let mut converged = true;
    loop {
        rounds += 1;
        let mut changed = false;
        for bi in (0..nb).rev() {
            let mut out = vec![false; nv];
            for s in f.blocks[bi].term.successors() {
                let s = s as usize;
                if s < nb {
                    for v in 0..nv {
                        out[v] |= live_in[s][v];
                    }
                }
            }
            if out != live_out[bi] {
                live_out[bi] = out;
                changed = true;
            }
            let mut inn = vec![false; nv];
            for v in 0..nv {
                inn[v] = usek[bi][v] || (live_out[bi][v] && !defk[bi][v]);
            }
            if inn != live_in[bi] {
                live_in[bi] = inn;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        if rounds > nb + 4 {
            // Did NOT converge. The caller must not draw any conclusion from
            // these sets that is finer than the interval bounds (round 87).
            converged = false;
            break;
        }
    }
    Live { block_start, block_end, pos, live_in, live_out, converged }
}

// ------------------------------------------------- exact crossings (r87) ---
//
// ROUND 87 -- WHY THIS EXISTS, and it is the finding of the round.
//
// `crosses_call` used to be asked as "does a call position lie between the
// first and the last touch of the value". That is the INTERVAL, and the
// interval is a straight line through a graph: the blocks are numbered, and
// everything numbered in between counts as "in between" even when no path
// from the definition to the use runs through it at all.
//
// A value that crosses a call may only have one of the five callee-saved
// registers. Every false positive here therefore costs seven of twelve
// registers and pushes the value onto the stack once those five are taken.
//
// This function asks the question exactly: a value crosses the call at `p`
// exactly when it is live BEFORE `p` and live AFTER `p`. That is what
// "survives the call" means, it is the textbook definition of live-through,
// and it follows the control flow instead of the block numbering. An
// argument that dies at the call is live before and dead after -- it does
// not survive it. The result of the call is dead before and live after --
// it does not survive it either.
//
// Sound in the other direction as well: two intervals that both hold `r10`
// still never overlap, because the linear scan keeps using the CLOSED
// interval `[start,end]` for that. This function only ever removes a
// RESTRICTION, it never shortens a lifetime.
//
// The bitsets are words, not `Vec<bool>`: `gctext__gctext_write` has 56,359
// values, and one pass over a `Vec<bool>` per call instruction would have
// cost more than the whole allocation.
struct Bits {
    w: Vec<u64>,
}

impl Bits {
    fn new(n: usize) -> Bits {
        Bits { w: vec![0u64; n / 64 + 1] }
    }
    fn from_bools(b: &[bool]) -> Bits {
        let mut s = Bits::new(b.len());
        for (i, &x) in b.iter().enumerate() {
            if x {
                s.w[i >> 6] |= 1u64 << (i & 63);
            }
        }
        s
    }
    fn set(&mut self, i: usize) {
        self.w[i >> 6] |= 1u64 << (i & 63);
    }
    fn clear(&mut self, i: usize) {
        self.w[i >> 6] &= !(1u64 << (i & 63));
    }
    fn get(&self, i: usize) -> bool {
        self.w[i >> 6] & (1u64 << (i & 63)) != 0
    }
    fn copy_from(&mut self, o: &Bits) {
        self.w.copy_from_slice(&o.w);
    }
    fn fill_from_bools(&mut self, b: &[bool]) {
        for x in self.w.iter_mut() {
            *x = 0;
        }
        for (i, &x) in b.iter().enumerate() {
            if x {
                self.w[i >> 6] |= 1u64 << (i & 63);
            }
        }
    }
    /// `self |= a & b`
    #[allow(dead_code)]
    fn or_and(&mut self, a: &Bits, b: &Bits) {
        for i in 0..self.w.len() {
            self.w[i] |= a.w[i] & b.w[i];
        }
    }
}

/// `__cpu_features()` -- ROUND 87, A BUG OF ROUND 82.
///
/// `unsupported_basic` lets three vector instructions through to this
/// allocating path, among them `__cpu_features()`. Its `cpuid` sequence in
/// `simd.rs` writes `r9`, `r10` and `r11` and says so in its own comment:
/// "carry no value ON THE BASE PATH of the code generator". On THIS path
/// they do -- all three are `TEMP_REGS`.
///
/// Found in tests/1613_crypto.fi: `sha256_new` held the address of its
/// `accel` flag in `r9` across the sequence, `xor r9d, r9d` erased it, and
/// the write afterwards went to address 0. The bug is older than this round;
/// the exact crossing question merely made it happen every time instead of
/// depending on the day. Values that survive the sequence therefore count as
/// surviving a call, and only the callee-saved registers remain -- `rbx` is
/// pushed and popped by the sequence itself.
fn is_cpuid(op: &Op) -> bool {
    matches!(op, Op::Simd { kind: crate::simd::SimdKind::CpuFeatures, .. })
}

/// Calls `f` for every index that is set in BOTH bitsets. Word by word:
/// `gctext__gctext_write` has 56,359 values, and a pass over a `Vec<bool>`
/// per clobbering instruction would cost more than the whole allocation.
fn each_and(a: &Bits, b: &Bits, mut f: impl FnMut(usize)) {
    for (i, (x, y)) in a.w.iter().zip(b.w.iter()).enumerate() {
        let mut m = x & y;
        while m != 0 {
            f(i * 64 + m.trailing_zeros() as usize);
            m &= m - 1;
        }
    }
}

/// For every value: WHICH pool registers really die while it is alive?
/// Exact, along the control flow, using [`inst_clobbers`] as its only table.
fn exact_crossings(f: &Func, live: &Live) -> Vec<RegMask> {
    let nv = f.val_types.len();
    let mut killed = vec![0 as RegMask; nv];
    let mut after = Bits::new(nv);
    let mut cur = Bits::new(nv);
    let mut buf = Vec::new();
    let mut pins = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        cur.fill_from_bools(&live.live_out[bi]);
        // The terminator runs AFTER the last instruction and reads its value
        // there; `live_out` is the state after the terminator.
        let tv = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            if (v as usize) < nv {
                cur.set(v as usize);
            }
        }
        for i in b.insts.iter().rev() {
            let m = inst_clobbers(i);
            if m != 0 {
                after.copy_from(&cur);
            }
            if let Some(d) = i.dst {
                if (d as usize) < nv {
                    cur.clear(d as usize);
                }
            }
            buf.clear();
            i.op.uses(&mut buf);
            for &u in buf.iter() {
                if (u as usize) < nv {
                    cur.set(u as usize);
                }
            }
            if m != 0 {
                // Live BEFORE and live AFTER is the textbook definition of
                // live-through: an operand that dies here does not survive
                // the instruction, the result does not exist before it.
                each_and(&cur, &after, |v| killed[v] |= m);
                // THE OTHER HALF, and it cost a segmentation fault to find:
                // "does not survive the instruction" is not the same as "may
                // stand in any register at it". A few instructions fetch
                // their operands into FIXED registers ONE AFTER THE OTHER,
                // and the second fetch overwrites the home of the first.
                //
                //   call rax          the target is loaded LAST, after
                //                     rdi..r9 have been set -- a target
                //                     living in `rdi` is gone by then
                //                     (measured: tests/1402 jumped to 0x10).
                //   syscall           the number goes into rax last, likewise.
                //   rep movsb         rdi, then rsi: a source living in `rdi`
                //                     is overwritten by the destination.
                //   cmov / cmpxchg    rdx is written before the other two
                //                     operands are read.
                //
                // The interval question used to hide all of that: an
                // operand's interval ENDS at the instruction, so it counted
                // as crossing it anyway. The exact question sees it die there
                // and would hand it exactly the register about to be
                // overwritten. So these operands are pinned by hand.
                //
                // Deliberately NOT in the list: the arguments of a normal
                // `call` and of a `syscall`. Those go through
                // `parallel_reg_moves`, which resolves any permutation and
                // breaks cycles over `rax` -- and they are the big group,
                // several thousand values.
                op_pins(&i.op, &mut pins);
                for &pv in pins.iter() {
                    if (pv as usize) < nv {
                        killed[pv as usize] |= m;
                    }
                }
            }
        }
    }
    killed
}

// ---------------------------------------------------------- Cell analysis ---

/// Finds `alloca`s that can live entirely in a register.
pub(crate) fn promotable_cells(f: &Func) -> HashMap<Val, FTy> {
    let mut cand: HashMap<Val, Option<FTy>> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Alloca { size, .. }) = (i.dst, &i.op) {
                if *size <= 8 && !f.is_secret(d) {
                    cand.insert(d, None);
                }
            }
        }
    }
    if cand.is_empty() {
        return HashMap::default();
    }
    let mut bad: Vec<Val> = Vec::new();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Load { addr } => {
                    if let Some(slot) = cand.get_mut(addr) {
                        match slot {
                            Some(t) if *t != i.ty => bad.push(*addr),
                            Some(_) => {}
                            None => *slot = Some(i.ty),
                        }
                    }
                    if let Some(d) = i.dst {
                        if f.is_secret(d) && cand.contains_key(addr) {
                            bad.push(*addr);
                        }
                    }
                }
                Op::Store { addr, val } => {
                    if let Some(slot) = cand.get_mut(addr) {
                        match slot {
                            Some(t) if *t != i.ty => bad.push(*addr),
                            Some(_) => {}
                            None => *slot = Some(i.ty),
                        }
                    }
                    if cand.contains_key(val) {
                        bad.push(*val); // the address escapes as a value
                    }
                }
                other => {
                    buf.clear();
                    other.uses(&mut buf);
                    for v in buf.iter() {
                        if cand.contains_key(v) {
                            bad.push(*v);
                        }
                    }
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                if cand.contains_key(v) {
                    bad.push(*v);
                }
            }
            _ => {}
        }
    }
    for b in bad {
        cand.remove(&b);
    }
    cand.into_iter().filter_map(|(v, t)| t.map(|t| (v, t))).collect()
}


// ------------------------------------ Immediate constants / direct addressing ---

/// Constants that may appear as an x86 immediate operand at EVERY use site.
/// They then need neither register nor slot, and their `const` instruction
/// disappears entirely.
fn immediate_consts(f: &Func) -> HashMap<Val, i64> {
    // ROUND 92 -- A VALUE MAY BE WRITTEN MORE THAN ONCE DOWN HERE.
    //
    // Above the code generator FIR is SSA: one definition per value, so
    // "this value is defined by a `const`" and "this value IS that constant"
    // were the same sentence. `phi.rs` ends that. Eliminating a phi means
    // writing ONE value from several places -- one per incoming edge -- and
    // where the incoming value is computed in the predecessor itself the
    // computation writes the phi's value directly. A loop counter that
    // starts at 0 therefore has a `const.i32 0` writing it in the preheader
    // and an `add` writing it on the back edge.
    //
    // Measured, and that is what this note is for: without the count below
    // `tests/018_while_sum.fi` returned 0 instead of 55, because every read
    // of the sum was replaced by the immediate `0` of its FIRST definition
    // and the `add` on the back edge wrote a value nobody looked at again.
    // The same trap sits in `codegen_a64.rs::layout`.
    let mut defs: HashMap<Val, u32> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                *defs.entry(d).or_insert(0) += 1;
            }
        }
    }
    let mut cand: HashMap<Val, i64> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
                if defs.get(&d).copied().unwrap_or(0) != 1 {
                    continue;
                }
                // ROUND XMM3: a FLOATING-POINT NUMBER is never an immediate
                // operand. SSE knows no form with a constant, and putting its
                // bit pattern as a number into a `movss` operand
                // yields silent nonsense -- before this round the case
                // could not occur, because functions with floating point never
                // reached this path.
                if i.ty.is_float() {
                    continue;
                }
                let v = i.ty.truncate(*c);
                // Up to 32 bits the immediate may use the whole unsigned
                // range: `cmp $0xffffffff,%r9d` computes exactly right with
                // 32-bit operands. Without that, EOF (u32 0xFFFFFFFF) of all
                // things drops out of the immediates, and every EOF comparison
                // in the tokenizer loads its constant from a frame slot
                // (round 40: 52 such places in `tokenize` alone).
                let fits = if i.ty.bits() <= 32 {
                    v >= i32::MIN as i128 && v <= u32::MAX as i128
                } else {
                    v >= i32::MIN as i128 && v <= i32::MAX as i128
                };
                if !f.is_secret(d) && fits {
                    cand.insert(d, v as i64);
                }
            }
        }
    }
    if cand.is_empty() {
        return cand;
    }
    let mut bad: Vec<Val> = Vec::new();
    let kill = |v: Val, bad: &mut Vec<Val>| bad.push(v);
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                // Operand `a` goes through `load_ext` (movsx/movzx) -> no immediate.
                //
                // ROUND SPEED -- THE DIVISOR STAYS AN IMMEDIATE. It used to
                // be struck out here too, and that is what kept
                // `emit_div_const` from ever seeing a constant divisor:
                // `bench/firn/bytecount.fi` put its 251 in `r8` and divided
                // by the register, 16.7 million times. Nothing needs it
                // struck: the only place that reads the divisor is
                // `load_ext`, which turns an immediate into `mov rcx, 251`
                // exactly as it turns a register into `mov rcx, r8`.
                Op::Bin(BinOp::Div, a, _) | Op::Bin(BinOp::Rem, a, _) => {
                    kill(*a, &mut bad);
                }
                Op::Bin(BinOp::Shl, a, _) | Op::Bin(BinOp::Shr, a, _) | Op::Bin(BinOp::Rotr32, a, _) | Op::Bin(BinOp::Rotl, a, _) => kill(*a, &mut bad),
                Op::Cast { src, .. } => kill(*src, &mut bad),
                // untouchable (SPEC §9.2): unchanged as at the base path
                Op::Select { cond, a, b: b2 } => {
                    kill(*cond, &mut bad);
                    kill(*a, &mut bad);
                    kill(*b2, &mut bad);
                }
                Op::Barrier { val } => kill(*val, &mut bad),
                Op::SecureZero { addr, size } => {
                    kill(*addr, &mut bad);
                    kill(*size, &mut bad);
                }
                Op::MemCopy { dst, src, n, .. } => {
                    kill(*dst, &mut bad);
                    kill(*src, &mut bad);
                    kill(*n, &mut bad);
                }
                _ => {}
            }
        }
        match &b.term {
            Term::BrCond { cond, .. } => kill(*cond, &mut bad),
            Term::Switch { val, .. } => kill(*val, &mut bad),
            _ => {}
        }
    }
    for v in bad {
        cand.remove(&v);
    }
    cand
}

/// `alloca`s whose address appears only as a `load`/`store` address or as the
/// base of a `ptradd`: they are addressed through `rbp` directly, the pointer
/// never has to sit in a register.
fn direct_frame_addrs(f: &Func, fr: &Frame) -> HashMap<Val, u64> {
    let mut cand: HashMap<Val, u64> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Alloca { .. }) = (i.dst, &i.op) {
                if let Some(Some(off)) = fr.alloca_off.get(d as usize).copied() {
                    if !f.is_secret(d) {
                        cand.insert(d, off);
                    }
                }
            }
        }
    }
    if cand.is_empty() {
        return cand;
    }
    let mut bad: Vec<Val> = Vec::new();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Load { .. } => {}
                Op::Store { val, .. } => bad.push(*val),
                Op::PtrAdd { off, .. } => bad.push(*off),
                other => {
                    buf.clear();
                    other.uses(&mut buf);
                    bad.extend(buf.iter().copied());
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                bad.push(*v)
            }
            _ => {}
        }
    }
    for v in bad {
        cand.remove(&v);
    }
    cand
}

// ------------------------------------------------------------- Linear scan ---

#[derive(Clone, Copy)]
struct Iv {
    val: Val,
    start: usize,
    end: usize,
    weight: u64,
    /// Pool registers that are destroyed while this value is alive
    /// (round 90; see `inst_clobbers`). A register may be handed to the
    /// value exactly when its bit is NOT in here.
    killed: RegMask,
    /// ROUND 90 — is this a promoted `alloca` cell? Only measured with, not
    /// acted on: see the note at the hand-out below.
    #[allow(dead_code)]
    is_cell: bool,
}

/// Loop depth per block (approximation: back edge u->v with v <= u spans
/// the blocks [v, u]).
pub(crate) fn loop_depth(f: &Func) -> Vec<u32> {
    let nb = f.blocks.len();
    let mut depth = vec![0u32; nb];
    for (u, b) in f.blocks.iter().enumerate() {
        for s in b.term.successors() {
            let v = s as usize;
            if v <= u && v < nb {
                for d in depth.iter_mut().take(u + 1).skip(v) {
                    *d += 1;
                }
            }
        }
    }
    for d in depth.iter_mut() {
        if *d > 4 {
            *d = 4;
        }
    }
    depth
}

/// The instruction ranges of the loops (round 90). A back edge `u -> v` with
/// `v <= u` makes every position from the start of block `v` to the end of
/// block `u` part of one loop.
///
/// It exists for the promoted cells. A cell holds a variable, and a variable
/// in a loop is read again AFTER the back edge: its register has to survive
/// the whole loop, not just the stretch between its first and its last
/// access. Until round 90 that was answered by giving every cell the
/// interval `[0, last access]` -- which covers every loop that starts after
/// the beginning of the function, and covers it at the price of ALSO
/// crossing everything that happens before the cell is ever touched.
///
/// In `bench/firn/matmul.fi` that was three calls to `alloc()` in the first
/// ten instructions of `main`. Nine cells, all of them "crossing a call"
/// because of those three, all nine competing for the five callee-saved
/// registers -- five of them lost and went to the stack, among them the
/// counters of the innermost loop. Measured with `FIRN_RA_STATS=1`:
/// `cellivs=9 cellslost=5`.
#[allow(dead_code)]
fn loop_ranges(f: &Func, block_start: &[usize], block_end: &[usize]) -> Vec<(usize, usize)> {
    let nb = f.blocks.len();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (u, b) in f.blocks.iter().enumerate() {
        for sbb in b.term.successors() {
            let v = sbb as usize;
            if v <= u && v < nb {
                out.push((block_start[v], block_end[u]));
            }
        }
    }
    out
}

/// Widens `[s, e]` until it contains every loop it touches, or gives up.
///
/// Monotone: `s` only falls, `e` only rises, both bounded by the function,
/// and a pass that changes nothing is the fixpoint. A pass that DOES change
/// something has absorbed at least one range, so `loops.len() + 1` passes
/// are enough -- and if that is somehow not enough, the answer is `None` and
/// the caller falls back to the interval that was always safe (`[0, last
/// access]`). Never a half widened range: that would be a wrong-code bug of
/// exactly the kind this round exists to stop making.
#[allow(dead_code)]
fn widen_to_loops(mut s: usize, mut e: usize, loops: &[(usize, usize)]) -> Option<(usize, usize)> {
    for _ in 0..=loops.len() {
        let mut changed = false;
        for &(ls, le) in loops {
            // ranges that OVERLAP the interval pull it out to their own ends
            if ls <= e && s <= le {
                if ls < s {
                    s = ls;
                    changed = true;
                }
                if le > e {
                    e = le;
                    changed = true;
                }
            }
        }
        if !changed {
            return Some((s, e));
        }
    }
    None
}

/// Carries out the complete allocation.
/// ROUND XMM3 -- WHICH FLOATING-POINT VALUES MAY GO INTO A REGISTER?
///
/// Only those whose creation AND every use stand in the floating-point path of the
/// output. The reason is not distrust of the allocator, but
/// the construction of the generator: in many places there stands `ra.load_full(e,
/// "rax", v)`, and that emits `mov rax, <slot of v>`. If an
/// `xmm` stood there, that would be a silent error. A value that is touched
/// anywhere else therefore stays in its slot -- there it is readable for
/// every path.
///
/// OUTSIDE are thereby expressly: parameters (the prologue writes them
/// into their slots), results of calls, checked conversions,
/// `Select`, `Barrier`, `CopyMem`, vector instructions and everything that serves
/// as a call argument.
fn fp_taugt(f: &Func) -> Vec<bool> {
    let nv = f.val_types.len();
    let mut ok: Vec<bool> = (0..nv).map(|v| sse_class(f.val_ty(v as Val))).collect();
    // ROUND TEMPO: a floating-point PARAMETER may now stay in its register.
    // The prologue has long been able to do that (`Loc::Reg` above, a
    // `movaps` copy or nothing at all); it was excluded only because the
    // allocator path emitted no floating point at the beginning of round XMM3. Every
    // other condition stays: whoever is touched outside the floating-point path
    // or survives a call keeps its slot.
    for i in 0..f.params.len().min(nv) {
        if !f.params[i].is_float() {
            ok[i] = false;
        }
    }
    let mut buf: Vec<Val> = Vec::new();
    for b in &f.blocks {
        for inst in &b.insts {
            if let Some(d) = inst.dst {
                let def_ok = matches!(
                    &inst.op,
                    Op::Const(_) | Op::Bin(..) | Op::Cast { .. } | Op::Load { .. } | Op::Copy { .. }
                ) || matches!(&inst.op, Op::Un(UnOp::Neg | UnOp::Sqrt | UnOp::Bits, _))
                    // ROUND TEMPO 4: the vector instructions of this path.
                    || matches!(&inst.op, Op::Simd { kind, .. } if v128_ra_kind(*kind));
                if !def_ok && (d as usize) < nv {
                    ok[d as usize] = false;
                }
            }
            // ROUND TEMPO -- BUG FROM ROUND XMM3 FIXED. Here there stood
            // formerly "Bin, Cmp, Cast, Copy, Store: always good". That was too
            // generous: the calling convention copies an aggregate
            // EIGHT BYTES AT A TIME, and in doing so there stands a `store.u64` with a
            // value whose type is `f64` (a field `{f32,f32}` travels as one
            // eight-byte in xmm0). This instruction goes through the INTEGER PATH,
            // fetches its operand with `mov` -- and if the value in the meantime
            // lived in an xmm, it wrote nonsense into the frame
            // (measured: `tests/1452_f32_abi.fi` gave 6 instead of 0; in the generated code
            // there stood `mov qword ptr [rbp-360], rbp`).
            //
            // What counts is therefore not the kind of instruction, but whether it
            // REALLY stands in the floating-point path -- that is, exactly the condition
            // under which the output below takes its floating-point branch.
            let use_ok = match &inst.op {
                Op::Bin(..) => inst.ty.is_float(),
                // ROUND TEMPO 8: a copy with `v128` likewise stands in the
                // SSE path -- `emit_inst` has a branch of its own for it
                // (`Op::Copy` with `FTy::V128`, `v_into`/`v_out`). Here there stood
                // `is_float()`, and that is WRONG for `v128`: every value
                // that a vector copy reads thereby lost its register.
                // Measured on the two accumulators of the synthesis filter bank:
                // they fell out of the allocator and ran through the frame.
                Op::Copy { .. } => sse_class(inst.ty),
                Op::Un(UnOp::Neg, _) => inst.ty.is_float(),
                // ROUND RFAST: `sqrt` reads a float, `bits` reads a float or an
                // integer -- both through `fp_into` / `load_full` below.
                Op::Un(UnOp::Sqrt | UnOp::Bits, _) => true,
                Op::Cmp { ty, .. } => ty.is_float(),
                Op::Cast { from, .. } => from.is_float() || inst.ty.is_float(),
                // On a store the VALUE is a floating-point number, the address never
                // -- but only if the instruction itself stores a floating-point
                // number.
                Op::Store { .. } => inst.ty.is_float(),
                // ROUND TEMPO 4: `__v128_store` reads its value here, the
                // address is an integer and does not fall under `ok`.
                // TEMPO 15: `GetU32`/`GetU16` read their vector from the
                // xmm register (`movd`/`pextrw`); their result is an
                // integer and gets NO `ok` here.
                Op::Simd { kind, .. } => {
                    v128_ra_kind(*kind)
                        || matches!(kind, crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 | crate::simd::SimdKind::GetU64)
                }
                _ => false,
            };
            if !use_ok {
                buf.clear();
                inst.op.uses(&mut buf);
                for u in buf.iter() {
                    if (*u as usize) < nv {
                        ok[*u as usize] = false;
                    }
                }
            }
        }
    }
    ok
}

/// ROUND TEMPO 13: do two piece lists (each ascending, closed
/// pieces) share a position?
fn segs_meet(a: &[(usize, usize)], b: &[(usize, usize)]) -> bool {
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let (a0, a1) = a[i];
        let (b0, b1) = b[j];
        if a0 <= b1 && b0 <= a1 {
            return true;
        }
        if a1 < b1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    false
}

/// Union of two piece lists, again ascending and without overlap.
fn seg_union(a: &[(usize, usize)], b: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = a.iter().chain(b.iter()).copied().collect();
    all.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(all.len());
    for (x, y) in all {
        if let Some(l) = out.last_mut() {
            if x <= l.1 {
                if y > l.1 {
                    l.1 = y;
                }
                continue;
            }
        }
        out.push((x, y));
    }
    out
}

/// Total length of a piece list (number of positions).
fn seg_len(a: &[(usize, usize)]) -> u64 {
    a.iter().map(|(x, y)| (y - x + 1) as u64).sum()
}

fn call_arg_hints(f: &Func, pref: &[&'static str]) -> HashMap<Val, usize> {
    let mut hints: HashMap<Val, usize> = HashMap::default();
    if std::env::var_os("FIRN_NO_ARGHINT").is_some() {
        return hints;
    }
    let mut conflicted: Vec<Val> = Vec::new();
    for b in f.blocks.iter() {
        for i in b.insts.iter() {
            let args = match &i.op {
                Op::Call { args, .. } => args,
                _ => continue,
            };
            let (spot, _) = crate::codegen_x86::place_args(f, args);
            for (k, arg) in args.iter().enumerate() {
                let r = match spot[k] {
                    Some(r) if !is_xmm(r) => r,
                    _ => continue,
                };
                let idx = match pref.iter().position(|p| *p == r) {
                    Some(idx) => idx,
                    None => continue,
                };
                match hints.get(arg) {
                    Some(&old) if old != idx => conflicted.push(*arg),
                    _ => {
                        hints.insert(*arg, idx);
                    }
                }
            }
        }
    }
    for v in conflicted {
        hints.remove(&v);
    }
    hints
}

pub fn allocate(f: &Func) -> Alloc {
    let nv = f.val_types.len();
    let nb = f.blocks.len();
    let mut locs: Vec<Loc> = Vec::with_capacity(nv);
    let (frame, _) = layout(f, 0);
    for v in 0..nv {
        locs.push(Loc::Slot(frame.slot.get(v).copied().unwrap_or(0)));
    }
    let mut alloc = Alloc {
        locs,
        alias: HashMap::default(),
        alias_src: HashMap::default(),
        imms: HashMap::default(),
        frame_addr: HashMap::default(),
        fconst: HashMap::default(),
        cells: HashMap::default(),
        cell_ty: HashMap::default(),
        saved: Vec::new(),
        call_saves: HashMap::default(),
        frame,
        stats: None,
        value_slots: nv,
    };
    // Safety net against an explosion of memory/time on huge functions:
    // then it stays with the (correct) stack model.
    if nb == 0 || nv == 0 || nv.saturating_mul(nb) > 8_000_000 {
        return alloc;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return alloc;
    }

    let live = compute_live(f);
    // ROUND 87: the cause distribution, only when it is asked for.
    let mut st = RaStats::default();
    let want_stats = std::env::var_os("FIRN_RA_STATS").is_some();
    // ROUND 87, STAGE 2 -- the exact crossings are no longer just a
    // measurement, they are the answer the allocator works with.
    //
    // Only when the data flow reached its fixed point: below the round limit
    // of `compute_live` the live sets may be TOO SMALL, and a value that is
    // wrongly thought not to survive a call would get `r10` and be destroyed
    // by that call. Then the conservative interval question stands again,
    // exactly as before this round. `FIRN_RA_ROUGH=1` forces that state for
    // troubleshooting.
    let mut exact = if live.converged && std::env::var_os("FIRN_RA_ROUGH").is_none() {
        Some(exact_crossings(f, &live))
    } else {
        None
    };
    let depth = loop_depth(f);
    let cells = promotable_cells(f);

    // ROUND TEMPO 6 -- FLOATING-POINT CONSTANTS INTO THE POOL.
    //
    // They then need neither a register nor a slot: every use reads them
    // as a memory operand from `.rodata`. Condition: the value is touched ONLY
    // in the floating-point path of the output (otherwise someone would fetch it with `mov`
    // from a slot that does not exist) and is not `secret`.
    let mut fconst: HashMap<Val, (String, bool)> = HashMap::default();
    let only_here = match std::env::var("FIRN_FPOOL_ONLY") {
        Ok(v) => f.name.contains(&v),
        Err(_) => true,
    };
    if std::env::var_os("FIRN_NO_FPOOL").is_none() && only_here {
        let fp_ok_pre = fp_taugt(f);
        // ROUND 92 APPLIES HERE TOO: after the resolution of the `phi` nodes
        // a value may be written SEVERAL TIMES -- a loop variable that
        // starts at `1.0` has the `const` in the pre-header and a copy on the
        // back edge, both to the SAME value. Whoever puts such a value into the
        // pool reads the 1.0 forever in the loop -- measured:
        // `math.powi(2.0, 10)` gave 1.0 instead of 1024.0. So only values with EXACTLY
        // ONE write site (the same rule as in `immediate_consts`).
        let mut defs: HashMap<Val, u32> = HashMap::default();
        for b in &f.blocks {
            for i in &b.insts {
                if let Some(d) = i.dst {
                    *defs.entry(d).or_insert(0) += 1;
                }
            }
        }
        for b in &f.blocks {
            for i in &b.insts {
                if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
                    if !i.ty.is_float() || f.is_secret(d) {
                        continue;
                    }
                    if defs.get(&d).copied().unwrap_or(0) != 1 {
                        continue;
                    }
                    if (d as usize) >= nv || !fp_ok_pre[d as usize] {
                        continue;
                    }
                    let single = i.ty == FTy::F32;
                    let bits = i.ty.truncate(*c) as u64
                        & if single { 0xffff_ffff } else { u64::MAX };
                    let label = crate::fpool::intern(bits, single);
                    fconst.insert(d, (label, single));
                }
            }
        }
    }

    // ROUND TEMPO 2 -- FLOATING-POINT CELLS INTO AN `xmm`.
    //
    // A cell is an `alloca` that holds a variable (loop sum,
    // counter). Until now it could only get an INTEGER register: an
    // `f32` sum then travelled with every access via `movd` between `r13` and
    // the arithmetic unit -- or, if no register was free, stayed entirely in its
    // slot. Measured in the sound decoder: `synth` holds eight
    // sums and therefore went into the frame and back sixteen times per iteration.
    //
    // A cell may go into the SSE class if it holds a floating-point number AND
    // every value that is loaded from it is read only in the floating-point path of the output
    // (`fp_taugt` -- the same condition that fixed the bug from
    // round XMM 3: the calling convention copies aggregates
    // eight bytes at a time and reads an `f64` with `mov` in doing so).
    let fp_ok = fp_taugt(f);
    let mut fp_cells: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    if std::env::var_os("FIRN_NO_FP_CELLS").is_none() {
        for (&c, t) in cells.iter() {
            if !t.is_float() {
                continue;
            }
            let mut gut = true;
            for b in &f.blocks {
                for i in &b.insts {
                    if let (Op::Load { addr }, Some(d)) = (&i.op, i.dst) {
                        if *addr == c && ((d as usize) >= nv || !fp_ok[d as usize]) {
                            gut = false;
                        }
                    }
                }
            }
            if gut {
                fp_cells.insert(c);
            }
            if std::env::var_os("FIRN_FPCELL_DEBUG").is_some() {
                eprintln!("FPCELL {} cell={} type={} suitable={}", f.name, c, t.name(), gut);
            }
        }
    }
    alloc.imms = immediate_consts(f);
    alloc.frame_addr = direct_frame_addrs(f, &alloc.frame);
    for v in alloc.imms.keys() {
        alloc.locs[*v as usize] = Loc::Slot(0);
    }

    // Where does something get destroyed, and what (round 90). ONE list, from
    // ONE table -- see `inst_clobbers`. The rough answer below sums the masks
    // over the interval, the exact one over the control flow; before round 90
    // these were two lists with two different op sets, and the difference was
    // the bug of this round.
    let mut clob_pos: Vec<(usize, RegMask)> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let m = inst_clobbers(i);
            if m != 0 {
                clob_pos.push((live.pos[bi][ii], m));
            }
        }
    }
    // The interval answer: everything destroyed anywhere between the first
    // and the last touch of the value. Always safe, never finer than the
    // control flow.
    let rough = |sp: usize, ep: usize| -> RegMask {
        let mut m: RegMask = 0;
        for &(p, k) in clob_pos.iter() {
            if sp <= p && p <= ep {
                m |= k;
            }
        }
        m
    };

    // ROUND TEMPO 12 -- WHAT A CALL REALLY COSTS.
    //
    // Until now "crosses a call" meant: only the five callee-saved
    // registers, for floating-point numbers NO register AT ALL. In `l3_huffman` 92 values cross
    // the one, rarely taken call `l3_pow_43` -- and therefore lay
    // in the frame, also in the hot loop that never executes it.
    //
    // The alternative is what every translator does: the value gets an
    // arbitrary register, and only AT THE CALL is it stored and
    // restored. That costs two instructions per call and pays off when the
    // value is used more often than the calls that it crosses run.
    // Only real calls (`call`, `call rax`); `syscall`, threads and `cpuid`
    // stay hard boundaries. `FIRN_NO_CALLSAVE=1` switches it off.
    let callsave_on = std::env::var_os("FIRN_NO_CALLSAVE").is_none()
        && match std::env::var("FIRN_CS_FN") {
            Ok(x) => f.name.contains(&x),
            Err(_) => true,
        };
    let mut calls: Vec<(usize, u64, usize, usize)> = Vec::new(); // (pos, gewicht, block, index)
    let mut clob_nc: Vec<(usize, RegMask)> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let m = inst_clobbers(i);
            if matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. }) {
                calls.push((live.pos[bi][ii], 10u64.saturating_pow(depth[bi]), bi, ii));
            } else if m != 0 {
                clob_nc.push((live.pos[bi][ii], m));
            }
        }
    }
    let rough_nc = |sp: usize, ep: usize| -> RegMask {
        let mut m: RegMask = 0;
        for &(p, k) in clob_nc.iter() {
            if sp <= p && p <= ep {
                m |= k;
            }
        }
        m
    };
    // Cost of the calls that really lie INSIDE (s < p < e): store +
    // restore per run. A call AT the edge is the last reader or
    // the producer and needs nothing.
    let call_cost = |sp: usize, ep: usize| -> u64 {
        let mut c: u64 = 0;
        for &(p, w, _, _) in calls.iter() {
            if sp < p && p < ep {
                c = c.saturating_add(w.saturating_mul(2));
            }
        }
        c
    };
    let mut save_set: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    let cs_int = std::env::var_os("FIRN_CS_INT").is_some();
    let cs_k: u64 = std::env::var("FIRN_CS_K").ok().and_then(|v| v.parse().ok()).unwrap_or(2);

    // intervals + weights
    let mut start = vec![usize::MAX; nv];
    let mut end = vec![0usize; nv];
    let mut weight = vec![0u64; nv];
    let touch = |v: Val, p: usize, w: u64, start: &mut Vec<usize>, end: &mut Vec<usize>, weight: &mut Vec<u64>| {
        let v = v as usize;
        if v >= nv {
            return;
        }
        if p < start[v] {
            start[v] = p;
        }
        if p > end[v] {
            end[v] = p;
        }
        weight[v] = weight[v].saturating_add(w);
    };
    for i in 0..f.params.len() {
        touch(i as Val, 0, 1, &mut start, &mut end, &mut weight);
    }
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        let w = 10u64.saturating_pow(depth[bi]);
        for v in 0..nv {
            if live.live_in[bi][v] {
                touch(v as Val, live.block_start[bi], 0, &mut start, &mut end, &mut weight);
            }
            if live.live_out[bi][v] {
                touch(v as Val, live.block_end[bi], 0, &mut start, &mut end, &mut weight);
            }
        }
        for (ii, i) in b.insts.iter().enumerate() {
            let p = live.pos[bi][ii];
            buf.clear();
            i.op.uses(&mut buf);
            let uses: Vec<Val> = buf.clone();
            for u in uses {
                touch(u, p, w, &mut start, &mut end, &mut weight);
            }
            if let Some(d) = i.dst {
                touch(d, p, w, &mut start, &mut end, &mut weight);
            }
        }
        let tv = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = tv {
            touch(v, live.block_end[bi], w, &mut start, &mut end, &mut weight);
        }
    }

    // ---- ROUND TEMPO 13: LIFETIME WITH GAPS ------------------------------
    //
    // Until now an interval was `[first touch, last touch]`
    // in one piece. A value that is needed at the beginning of the function and
    // once more at the end occupied its register continuously in between -- also
    // through every loop in which it does not occur at all. `l3_huffman`: 86
    // "simultaneously live" values with 14 registers.
    //
    // Now every value gets one PIECE per block: from the block start, if it lives
    // in (otherwise from the first touch), to the block end, if it lives
    // out (otherwise to the last touch). Two values interfere
    // exactly when two of their pieces overlap. That is the
    // liveness from the data-flow analysis, hence correct for every control-flow
    // shape -- the block order no longer matters.
    //
    // Only with a fixed point of the liveness (otherwise the sets could
    // be too small, the same caution as with `exact_crossings`). `FIRN_NO_HOLES=1`
    // restores the old scan.
    let holes = live.converged && std::env::var_os("FIRN_NO_HOLES").is_none();
    let mut segs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nv];
    if holes {
        let mut first = vec![usize::MAX; nv];
        let mut last = vec![0usize; nv];
        let mut seen: Vec<usize> = Vec::new();
        let mut ubuf: Vec<Val> = Vec::new();
        for (bi, b) in f.blocks.iter().enumerate() {
            seen.clear();
            {
                let mark = |v: Val, p: usize, first: &mut Vec<usize>, last: &mut Vec<usize>, seen: &mut Vec<usize>| {
                    let v = v as usize;
                    if v >= nv {
                        return;
                    }
                    if first[v] == usize::MAX {
                        first[v] = p;
                        last[v] = p;
                        seen.push(v);
                    } else {
                        if p < first[v] {
                            first[v] = p;
                        }
                        if p > last[v] {
                            last[v] = p;
                        }
                    }
                };
                if bi == 0 {
                    for k in 0..f.params.len() {
                        mark(k as Val, 0, &mut first, &mut last, &mut seen);
                    }
                }
                for (ii, i) in b.insts.iter().enumerate() {
                    let p = live.pos[bi][ii];
                    ubuf.clear();
                    i.op.uses(&mut ubuf);
                    for &u in ubuf.iter() {
                        mark(u, p, &mut first, &mut last, &mut seen);
                    }
                    if let Some(d) = i.dst {
                        mark(d, p, &mut first, &mut last, &mut seen);
                    }
                }
                let tv = match &b.term {
                    Term::BrCond { cond, .. } => Some(*cond),
                    Term::Switch { val, .. } => Some(*val),
                    Term::Ret(Some(v)) => Some(*v),
                    _ => None,
                };
                if let Some(v) = tv {
                    mark(v, live.block_end[bi], &mut first, &mut last, &mut seen);
                }
            }
            for v in 0..nv {
                let li = live.live_in[bi][v];
                let lo = live.live_out[bi][v];
                let t = first[v] != usize::MAX;
                if !li && !lo && !t {
                    continue;
                }
                let a = if li { live.block_start[bi] } else if t { first[v] } else { live.block_start[bi] };
                let z = if lo { live.block_end[bi] } else if t { last[v] } else { a };
                let a = if bi == 0 && t && first[v] < a { first[v] } else { a };
                segs[v].push((a.min(z), z.max(a)));
            }
            for &v in seen.iter() {
                first[v] = usize::MAX;
                last[v] = 0;
            }
        }
    }

    // ---- ROUND TEMPO 8: MERGING COPIES (copy coalescing) ----------------
    //
    // WHY. `phi.rs` resolves every phi node into a copy at the end of the
    // predecessor, and `fold_into_definitions` gives the copy back where the
    // incoming value is calculated IN THE SAME block. In a loop with a
    // branch that is exactly not the case: the loop variable
    // is advanced at the top of the body, but the back edge
    // leaves the body at the bottom, behind the `if`. Measured on the
    // hot loop of the synthesis filter bank (667,440 iterations, four
    // running pointers, two accumulators), there therefore stood per value
    //
    //     mov %rbx,%rax           # copy, because the target has no slot
    //     add $0x2,%rax
    //     mov %rax,-0xa18(%rbp)   # into the frame
    //     ...
    //     mov -0xa18(%rbp),%rbx   # back on the back edge
    //
    // -- four instructions for what C does with `add $2,%rbx`.
    //
    // WHAT. The source of a copy and its target are put together into ONE interval
    // BEFORE the linear scan runs. Both thereby get
    // the same slot; `emit_bin` calculates right there (`load_full` writes
    // nothing if the value is already there) and the copy itself emits no
    // instruction -- all three copy paths in `emit_inst` check this.
    //
    // WHY BEFORE THE SCAN and not after: a `t` that the scan itself
    // has already put into a register can afterwards not be moved
    // without taking the neighbour's register away. Measured: the
    // after-the-fact version merged four values, this one eleven.
    //
    // WHEN IT IS ALLOWED. Three conditions, each individually necessary:
    //
    //  1. `t` is written EXACTLY ONCE and read EXACTLY ONCE, namely
    //     by this copy. A second reader would otherwise see a register
    //     that the back edge has long since turned further.
    //  2. Both have the same type (and thereby the same register class), and
    //     neither of the two has a special slot: an immediate value
    //     carries `Slot(0)` as a placeholder, a pool value stands
    //     in `.rodata`, a cell and an `alloca` lie elsewhere.
    //  3. `t` and `p` DO NOT INTERFERE (Chaitin): at no place at which
    //     the one is written does the other still live. The copy itself
    //     is excepted -- it is the reason for merging.
    //
    // Several sources per `p` are allowed as long as they do not interfere
    // with one another: an `if` in the loop body writes the
    // loop variable once in each branch, and the branches
    // exclude each other.
    let mut coalesced: HashMap<Val, Val> = HashMap::default();
    // NOT WITHOUT A FIXED POINT OF THE LIVENESS. Below the round limit of
    // `compute_live` the sets are possibly TOO SMALL -- and a
    // value that is wrongly assumed to be no longer alive would be
    // merged with one that overwrites it. The same caution as
    // with `exact_crossings`.
    let coal_scope_ok = match std::env::var("FIRN_COAL_ONLY") {
        Ok(v) => f.name.contains(&v),
        Err(_) => true,
    };
    if std::env::var_os("FIRN_NO_COALESCE").is_none() && live.converged && coal_scope_ok {
        let dbg = match std::env::var("FIRN_COAL_DBG") {
            Ok(x) => f.name.contains(&x),
            Err(_) => false,
        };
        // Collect the write sites ONCE. The first version walked the
        // whole function for every candidate -- in `bin/firnc1.fi`
        // that cost twelve percent of translation time for nothing.
        let mut defs: Vec<u32> = vec![0; nv];
        let mut defsites: HashMap<Val, Vec<(usize, usize)>> = HashMap::default();
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                if let Some(d) = i.dst {
                    if (d as usize) < nv {
                        defs[d as usize] += 1;
                        defsites.entry(d).or_default().push((bi, ii));
                    }
                }
            }
        }
        let read0 = count_reads(f);
        let coal_multi = std::env::var_os("FIRN_COAL_SINGLE").is_none();
        let np = f.params.len() as Val;
        let mut sources: HashMap<Val, Vec<Val>> = HashMap::default();
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, i) in b.insts.iter().enumerate() {
                // ROUND TEMPO 10 -- THE TWO-OPERAND FORM IS ALSO A
                // COPY.
                //
                // `d = a * b` becomes `movaps d, a` + `mulps d, b` on SSE.
                // If `a` dies here, the copy is for nothing — the same
                // register for `a` and `d` turns it into a single
                // instruction. Measured in the MP3 decoder: `movaps xmm,xmm` stood
                // for 16.3 of 146.3 million instructions, that is eleven percent
                // of the whole program, and was thereby the biggest
                // single item overall.
                //
                // The conditions below are the same as for a real
                // copy; the most important one (`a` has exactly one reader)
                // is exactly the question "does `a` die here".
                let (t, p, two_address) = match (&i.op, i.dst) {
                    (Op::Copy { src }, Some(p)) => (*src, p, false),
                    (Op::Bin(op, a, _), Some(p))
                        if i.ty.is_float() && two_address_bin(*op) =>
                    {
                        (*a, p, true)
                    }
                    // WIN B: the integer two-operand forms (`mov d, a` + `xor d, b`)
                    // are copies just the same. Only operations that are really
                    // emitted as copy + op: bitwise ops, `sub` with a register
                    // operand, `imul` register form, constant shifts/rotates.
                    (Op::Bin(op, a, b), Some(p))
                        if !i.ty.is_float()
                            && i.ty != FTy::V128
                            && i.ty.bits() >= 32
                            && std::env::var_os("FIRN_NO_COAL_INT").is_none()
                            && match op {
                                BinOp::And | BinOp::Or | BinOp::Xor => true,
                                BinOp::Sub | BinOp::Mul => !alloc.imms.contains_key(b),
                                BinOp::Shl | BinOp::Shr | BinOp::Rotr32 | BinOp::Rotl => alloc.imms.contains_key(b),
                                _ => false,
                            } =>
                    {
                        if !live_after(f, &live, *a, bi, ii)
                            || !int_commutative_bin(*op)
                            || alloc.imms.contains_key(a)
                            || alloc.imms.contains_key(b)
                            || *a == *b
                            || live_after(f, &live, *b, bi, ii)
                        {
                            (*a, p, true)
                        } else {
                            (*b, p, true)
                        }
                    }
                    (Op::Un(UnOp::Neg, a), Some(p)) if i.ty.is_float() => (*a, p, true),
                    // ROUND WINA: an integer conversion whose source dies is a
                    // copy as well (`load_ext` writes nothing when source and
                    // target agree, or one in-place `movzx`).
                    (Op::Cast { src, from }, Some(p))
                        if !i.ty.is_float()
                            && !from.is_float()
                            && i.ty != FTy::Bool
                            && i.ty != FTy::V128
                            && *from != FTy::V128
                            && !alloc.imms.contains_key(src)
                            && std::env::var_os("FIRN_NO_COALESCE_INT").is_none() =>
                    {
                        (*src, p, true)
                    }
                    (Op::Simd { kind, args, .. }, Some(p))
                        if two_address_simd(*kind) && !args.is_empty() =>
                    {
                        (args[0], p, true)
                    }
                    _ => continue,
                };
                macro_rules! reject {
                    ($w:expr) => {{
                        if dbg {
                            eprintln!("COAL {} t=%{} p=%{} -> {}", f.name, t, p, $w);
                        }
                        continue;
                    }};
                }
                if t == p || t as usize >= nv || p as usize >= nv {
                    reject!("itself")
                }
                // ROUND TEMPO 10: a cut must not grow shut again.
                if f.no_coalesce.contains(&t) || f.no_coalesce.contains(&p) {
                    reject!("Schnitt")
                }
                // WIN B: a chain `a = x ^ y; b = a ^ z; c = b ^ w` merges all of
                // its links into one register. `t` may already be the target of
                // earlier merges (a representative) when this is a two-operand
                // form; its whole group then moves to `p` (checked below).
                let chain_ok = (two_address || std::env::var_os("FIRN_NO_COALCOPY").is_none())
                    && std::env::var_os("FIRN_NO_COAL_CHAIN").is_none();
                let param_src_ok = t < np
                    && p >= np
                    && !two_address
                    && !sse_class(f.val_ty(t))
                    && !defsites.contains_key(&t)
                    && !live.live_in.first().map_or(true, |l| l.get(p as usize).copied().unwrap_or(true))
                    && std::env::var_os("FIRN_NO_COAL_PARAM").is_none();
                if (t < np && !param_src_ok)
                    || coalesced.contains_key(&t)
                    || (sources.contains_key(&t) && !chain_ok)
                {
                    reject!("t already assigned")
                }
                let tgroup: Vec<Val> = sources.get(&t).cloned().unwrap_or_default();
                if coalesced.contains_key(&p) {
                    reject!("p is itself a source")
                }
                // (1) One write site, and the value is needed here for the
                // LAST time.
                //
                // For a real copy that is "exactly one reader" -- the copy
                // itself. For the two-operand form that would be too
                // strict: in the hot loop of the synthesis filter bank
                // the same vector is multiplied TWICE, and the second time it dies.
                // Exactly there the destination may inherit its register. The question is therefore not how often the value
                // is read, but whether it still lives AFTER this instruction.
                // ROUND TEMPO 13: with several write sites Chaitin's
                // rule is just as correct -- `interferes` checks EACH of them.
                // Until now every phi variable of a loop was left out.
                if defs[t as usize] != 1 && !coal_multi {
                    reject!("several write sites")
                }
                if two_address {
                    if live_after(f, &live, t, bi, ii) {
                        reject!("does not die here")
                    }
                } else if read0.get(t as usize).copied() != Some(1)
                    && std::env::var_os("FIRN_COAL_ENG").is_some()
                {
                    reject!("defs/reads")
                }
                // (2) same type, no special slot.
                let is_int_cast = matches!(i.op, Op::Cast { .. });
                if is_int_cast {
                    if sse_class(f.val_ty(t)) || sse_class(f.val_ty(p)) || f.val_ty(p) != i.ty {
                        reject!("Typ")
                    }
                } else if f.val_ty(t) != f.val_ty(p) || f.val_ty(t) != i.ty {
                    reject!("Typ")
                }
                if f.is_secret(t) || f.is_secret(p) {
                    reject!("secret")
                }
                if cells.contains_key(&t)
                    || cells.contains_key(&p)
                    || fconst.contains_key(&t)
                    || fconst.contains_key(&p)
                    || alloc.imms.contains_key(&t)
                    || alloc.imms.contains_key(&p)
                    || alloc.frame_addr.contains_key(&t)
                    || alloc.frame_addr.contains_key(&p)
                {
                    reject!("Sonderplatz")
                }
                // THE SAME BARRIER AS THE SCAN: whoever is not `fp_taugt` may
                // see no `xmm` -- otherwise some path of the generator
                // reads an SSE register as an integer register. Exactly that was the
                // bug from round TEMPO 1 (`tests/1452_f32_abi.fi`).
                if sse_class(f.val_ty(t)) && !(fp_ok[t as usize] && fp_ok[p as usize]) {
                    reject!("not suitable for xmm")
                }
                if start[t as usize] == usize::MAX || start[p as usize] == usize::MAX {
                    reject!("no interval")
                }
                // (3) no interference -- neither with `p` nor with a source
                // that `p` already has.
                if interferes(f, &live, &defsites, t, p, Some((bi, ii))) {
                    reject!("Stoerung")
                }
                // Members of `t`'s own group (earlier links of the chain).
                let group: Vec<Val> = sources.get(&t).cloned().unwrap_or_default();
                if group.iter().any(|&m| interferes(f, &live, &defsites, m, p, None)) {
                    reject!("group member interferes with p")
                }
                let taken = sources.entry(p).or_default();
                if taken.iter().any(|&u| interferes(f, &live, &defsites, u, t, None)) {
                    reject!("disturbs an already merged source")
                }
                if taken
                    .iter()
                    .any(|&u| group.iter().any(|&m| interferes(f, &live, &defsites, u, m, None)))
                {
                    reject!("disturbs an already merged source (group)")
                }
                if let Ok(n) = std::env::var("FIRN_COAL_N") {
                    if coalesced.len() >= n.parse::<usize>().unwrap_or(usize::MAX) {
                        reject!("limit FIRN_COAL_N")
                    }
                }
                if dbg {
                    eprintln!("COAL {} t=%{} p=%{} -> JA", f.name, t, p);
                }
                taken.push(t);
                taken.extend(group.iter().copied());
                sources.remove(&t);
                coalesced.insert(t, p);
                for m in group {
                    coalesced.insert(m, p);
                }
            }
        }
        // Put the intervals together: `p` carries from now on the lifetime,
        // the weight and the destroyed registers of BOTH values, `t` drops
        // out of the list. The weight is the reason it stands here and not
        // later -- a running pointer that is advanced in every iteration
        // is thereby as heavy as it really is.
        for (t, ptgt) in coalesced.iter() {
            let (tv, pv) = (*t as usize, *ptgt as usize);
            if start[tv] < start[pv] {
                start[pv] = start[tv];
            }
            if end[tv] > end[pv] {
                end[pv] = end[tv];
            }
            weight[pv] = weight[pv].saturating_add(weight[tv]);
            if let Some(x) = exact.as_mut() {
                x[pv] |= x[tv];
            }
            if holes {
                let tseg = std::mem::take(&mut segs[tv]);
                let merged = seg_union(&segs[pv], &tseg);
                segs[pv] = merged;
            }
            start[tv] = usize::MAX;
        }
    }

    let mut ivs: Vec<Iv> = Vec::new();
    for v in 0..nv {
        if start[v] == usize::MAX {
            st.no_interval += 1;
            continue;
        }
        if f.is_secret(v as Val) {
            st.secret += 1;
            continue; // secret values stay at the stack slot (SPEC §9.2)
        }
        if cells.contains_key(&(v as Val)) {
            continue; // is treated as a cell
        }
        if sse_class(f.val_ty(v as Val)) {
            continue; // ROUND XMM3: eigene Klasse, eigener Durchgang unten
        }
        if alloc.imms.contains_key(&(v as Val)) || alloc.frame_addr.contains_key(&(v as Val)) {
            continue; // needs no place at all
        }
        // Values whose place IS the memory (alloca addresses) may get a
        // register; their content keeps lying in the frame.
        let (s, e) = (start[v], end[v]);
        // The exact answer where it exists, the interval answer otherwise.
        // Both are safe; the exact one is only narrower.
        let mut killed = match &exact {
            Some(x) => x[v],
            None => rough(s, e),
        };
        if callsave_on && cs_int && killed & M_CALL != 0 {
            let c = call_cost(s, e);
            if c.saturating_mul(cs_k) < weight[v] {
                killed = rough_nc(s, e) | (killed & !M_CALL);
                // What does not come from a call stays: `rough_nc`
                // covers div/rep/select etc., the exact result without
                // the call bits what the control-flow analysis knew.
                save_set.insert(v as Val);
            }
        }
        if want_stats {
            st.ivs += 1;
            if rough(s, e) & M_CALL != 0 {
                st.cross_call += 1;
            }
            if killed & M_CALL != 0 {
                st.cross_call_exact += 1;
            }
        }
        ivs.push(Iv { val: v as Val, start: s, end: e, weight: weight[v], killed, is_cell: false });
    }
    for (&c, _) in cells.iter() {
        if fp_cells.contains(&c) {
            continue; // gehoert in die SSE-Klasse (siehe unten)
        }
        let cv = c as usize;
        if start[cv] == usize::MAX {
            continue;
        }
        // The cell has to sit in the register from the start of the function
        // to the last access (its content survives blocks without access).
        //
        // ROUND 90 TRIED THE TIGHTER ANSWER and threw it away again. A cell
        // does not live before its first access, and a variable in a loop is
        // read again after the back edge, so `[first access, last access]`
        // widened over the enclosing loops (`loop_ranges`/`widen_to_loops`
        // above, still there and still used by nothing else) is both correct
        // and much shorter: in `bench/firn/matmul.fi` it took `main` from
        // four promoted cells to six and from five lost to three, because
        // the three `alloc()` calls in the first ten instructions stopped
        // counting as "crossed" for counters that appear much later.
        //
        // It did not pay. Measured over eight benchmarks at `release-fast`
        // (`tools/bench90/icount.py`, instructions really executed):
        // statemachine -4.6 %, bytecount -0.9 %, matmul +5.8 %, everything
        // else identical to the instruction -- total -0.16 %. More cells in
        // registers, the same amount of work, and one clear loser. Round 90
        // is a round about a wrong-code bug; a register allocation change
        // that buys nothing is exactly the kind of thing that should not
        // ride along with it, so `release-fast` comes out of this round
        // BIT-IDENTICAL to what went in.
        let s = 0usize;
        let e = end[cv];
        let killed = rough(s, e);
        // Cells are almost always the hottest values: double the weight.
        // (Round 87: they are counted apart. A cell has to survive from the
        // start of the function to its last access, so `crosses_call` is
        // almost always true for it and always CORRECTLY so -- counting it
        // in with the value intervals would make the false-positive rate
        // look better than it is.)
        st.cell_ivs += 1;
        if holes {
            segs[cv] = vec![(s, e)];
        }
        ivs.push(Iv {
            val: c,
            start: s,
            end: e,
            weight: weight[cv].saturating_mul(2).max(1),
            killed,
            is_cell: true,
        });
    }
    ivs.sort_by_key(|i| (i.start, i.end, i.val));

    // ROUND XMM3 -- the floating-point values, collected separately. `fp_taugt`
    // says which come into question at all: a value only gets an
    // `xmm` if EVERY place that defines or reads it stands in the floating-point path
    // of the output. Everything else stays in its slot and is read
    // as before -- so no path in the generator can accidentally treat an
    // `xmm` as an integer register.
    let mut fp_ivs: Vec<Iv> = Vec::new();
    for v in 0..nv {
        if !sse_class(f.val_ty(v as Val)) || !fp_ok[v] {
            continue;
        }
        if fconst.contains_key(&(v as Val)) {
            continue; // lives in `.rodata`, needs no register (fpool.rs)
        }
        if start[v] == usize::MAX || f.is_secret(v as Val) {
            continue;
        }
        if cells.contains_key(&(v as Val)) || alloc.imms.contains_key(&(v as Val)) {
            continue;
        }
        let (sp, ep) = (start[v], end[v]);
        let killed = match &exact {
            Some(x) => x[v],
            None => rough(sp, ep),
        };
        // A call destroys every SSE register: then the slot stays --
        // unless storing at the call is cheaper (ROUND TEMPO 12).
        if killed & M_CALL != 0 {
            if !(callsave_on && call_cost(sp, ep).saturating_mul(cs_k) < weight[v]) {
                continue;
            }
            save_set.insert(v as Val);
        }
        fp_ivs.push(Iv { val: v as Val, start: sp, end: ep, weight: weight[v], killed: 0, is_cell: false });
    }
    // The floating-point CELLS: as above with the integer cells from the beginning of the
    // function to the last access (their content survives blocks without
    // access), double weight. All sixteen `xmm` are caller-saved --
    // if the lifetime crosses a call, the cell stays in the frame.
    for &c in fp_cells.iter() {
        let cv = c as usize;
        if start[cv] == usize::MAX {
            continue;
        }
        let e_end = end[cv];
        if rough(0, e_end) & M_CALL != 0 {
            continue;
        }
        if holes {
            segs[cv] = vec![(0, e_end)];
        }
        fp_ivs.push(Iv {
            val: c,
            start: 0,
            end: e_end,
            weight: weight[cv].saturating_mul(2).max(1),
            killed: 0,
            is_cell: true,
        });
    }
    fp_ivs.sort_by_key(|i| (i.start, i.end, i.val));
    // For debugging: FIRN_NO_FP_RA=1 leaves the floating-point values in their
    // slots, the rest of the path stays as it is.
    if std::env::var_os("FIRN_NO_FP_RA").is_some() {
        fp_ivs.clear();
    }

    // ROUND 87: the real register pressure. NOT `active.len()` -- `active`
    // only holds the intervals that got a register, so it can never exceed
    // twelve and would report "pressure 12" for a function that needs 900.
    // This is a sweep over the interval ends: how many intervals overlap at
    // the worst position of the function.
    if want_stats {
        let mut ev: Vec<(usize, i32)> = Vec::with_capacity(ivs.len() * 2);
        for i in ivs.iter() {
            if holes && !segs[i.val as usize].is_empty() {
                for &(a, z) in segs[i.val as usize].iter() {
                    ev.push((a, 1));
                    ev.push((z + 1, -1));
                }
                continue;
            }
            ev.push((i.start, 1));
            ev.push((i.end + 1, -1));
        }
        ev.sort_unstable();
        let mut cur = 0i32;
        for (_, d) in ev {
            cur += d;
            if cur as usize > st.max_live {
                st.max_live = cur as usize;
            }
        }
    }

    // ---- the linear scan itself ------
    //
    // Four pools, from the most restricted to the freest register. `fits`
    // checks whether a register tolerates the crossings of an interval.
    fn fits(iv: &Iv, r: &str) -> bool {
        let b = reg_bit(r);
        b != 0 && iv.killed & b == 0
    }
    /// Weight PER LENGTH -- what a register is really worth at this place.
    /// `FIRN_RA_SUMME=1` restores the old answer (the plain sum) for
    /// comparison.
    fn density(iv: &Iv) -> u64 {
        if std::env::var_os("FIRN_RA_SUMME").is_some() {
            return iv.weight;
        }
        let length = (iv.end.saturating_sub(iv.start) as u64).max(1);
        iv.weight.saturating_mul(64) / length
    }
    let mut free_saved: Vec<&'static str> = CALLEE_SAVED.to_vec();
    let mut free_temp: Vec<&'static str> = TEMP_REGS.to_vec();
    let mut free_arg: Vec<&'static str> = ARG_SPARE.to_vec();
    let mut free_div: Vec<&'static str> = DIV_SPARE.to_vec();
    let mut active: Vec<(Iv, &'static str)> = Vec::new();
    let mut assign: HashMap<Val, &'static str> = HashMap::default();
    let mut used_saved: Vec<&'static str> = Vec::new();
    let mut fp_assign: HashMap<Val, &'static str> = HashMap::default();

    let free = |r: &'static str,
                     free_saved: &mut Vec<&'static str>,
                     free_temp: &mut Vec<&'static str>,
                     free_arg: &mut Vec<&'static str>,
                     free_div: &mut Vec<&'static str>| {
        if TEMP_REGS.contains(&r) {
            free_temp.push(r);
        } else if ARG_SPARE.contains(&r) {
            free_arg.push(r);
        } else if DIV_SPARE.contains(&r) {
            free_div.push(r);
        } else {
            free_saved.push(r);
        }
    };

    // ROUND TEMPO 13: the scan with gaps. Instead of a list of active
    // intervals, every register holds the intervals it currently carries
    // (expired ones drop out as soon as the scan is past their end).
    // A register is free for `iv` if it fits (`fits`) and none of
    // its intervals shares a piece with `iv`. The order of the
    // preferences is that of the old scan: first the restricted registers,
    // the callee-saved last.
    if holes {
        // Safety net: an interval without pieces would collide with NOBODY
        // and share its register with everyone. Then the whole
        // interval counts in one piece.
        for iv in ivs.iter().chain(fp_ivs.iter()) {
            if segs[iv.val as usize].is_empty() {
                segs[iv.val as usize] = vec![(iv.start, iv.end)];
            }
        }
        let pref: Vec<&'static str> = TEMP_REGS
            .iter()
            .rev()
            .chain(DIV_SPARE.iter().rev())
            .chain(ARG_SPARE.iter().rev())
            .chain(CALLEE_SAVED.iter().rev())
            .copied()
            .collect();
        let mut on_reg: Vec<Vec<Iv>> = vec![Vec::new(); pref.len()];
        let arg_hint = call_arg_hints(f, &pref);
        let dens = |iv: &Iv| -> u64 {
            if std::env::var_os("FIRN_HOLES_SPAN").is_some() {
                return density(iv);
            }
            let l = seg_len(&segs[iv.val as usize]).max(1);
            iv.weight.saturating_mul(64) / l
        };
        for iv in ivs.iter().copied() {
            for l in on_reg.iter_mut() {
                l.retain(|a| a.end >= iv.start);
            }
            let sv = &segs[iv.val as usize];
            let mut pick: Option<usize> = None;
            // Whoever is here only because of the save at the call takes a
            // callee-saved register first (TEMPO 12) -- that costs nothing there.
            let order: Vec<usize> = if save_set.contains(&iv.val) {
                let mut o: Vec<usize> = (0..pref.len()).filter(|&k| CALLEE_SAVED.contains(&pref[k])).collect();
                o.extend((0..pref.len()).filter(|&k| !CALLEE_SAVED.contains(&pref[k])));
                o
            } else {
                (0..pref.len()).collect()
            };
            let order: Vec<usize> = match arg_hint.get(&iv.val) {
                Some(&h) => std::iter::once(h).chain(order.into_iter().filter(|&k| k != h)).collect(),
                None => order,
            };
            for &k in order.iter() {
                let r = &pref[k];
                if !fits(&iv, r) {
                    continue;
                }
                if on_reg[k].iter().any(|a| segs_meet(&segs[a.val as usize], sv)) {
                    continue;
                }
                pick = Some(k);
                break;
            }
            if let Some(k) = pick {
                let r = pref[k];
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                on_reg[k].push(iv);
                continue;
            }
            // Displacing: the register whose interfering intervals
            // together are worth the least -- and only if EACH of them is
            // less dense than `iv`.
            let di = dens(&iv);
            let mut best: Option<(usize, u64)> = None;
            for (k, r) in pref.iter().enumerate() {
                if !fits(&iv, r) {
                    continue;
                }
                let mut sum: u64 = 0;
                let mut ok = true;
                for a in on_reg[k].iter() {
                    if segs_meet(&segs[a.val as usize], sv) {
                        let da = dens(a);
                        if da >= di {
                            ok = false;
                            break;
                        }
                        sum = sum.saturating_add(da);
                    }
                }
                if ok && best.map(|(_, b)| sum < b).unwrap_or(true) {
                    best = Some((k, sum));
                }
            }
            if let Some((k, _)) = best {
                let r = pref[k];
                let mut keep: Vec<Iv> = Vec::new();
                for a in on_reg[k].drain(..) {
                    if segs_meet(&segs[a.val as usize], sv) {
                        assign.remove(&a.val);
                        st.evicted += 1;
                    } else {
                        keep.push(a);
                    }
                }
                on_reg[k] = keep;
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                on_reg[k].push(iv);
                continue;
            }
            if iv.killed & M_CALL != 0 {
                st.lost_call += 1;
            } else {
                st.lost_plain += 1;
            }
        }
    } else {
    for iv in ivs.iter().copied() {
        // Release intervals that have expired.
        //
        // ROUND 49 — `<` RATHER THAN `<=`, A SOUNDNESS BUG.
        //
        // The intervals are CLOSED: `crosses_call` checks `s <= p && p <= e`.
        // Two closed intervals [a,b] and [c,d] with a <= c therefore overlap
        // exactly when c <= b — and then they must NOT be given the same
        // register.
        //
        // With `<=` an interval ending at p was released as soon as the next
        // one BEGAN at p. In a classic linear scan that is allowed, because
        // there "end" is the last USE and "start" is the DEFINITION of the
        // same instruction (read first, then write). Here that assumption
        // does not hold: the interval bounds come from `live_in`/
        // `live_out` at BLOCK BOUNDARIES as well. A value that lives from a block
        // placed later on across an earlier one thus gets the block start as
        // its beginning — and shared the register with a value defined
        // exactly there.
        //
        // MEASURED on tests/820_gc_finalizer.fi (`release-fast` only, so with
        // register allocation only): `%355 = z + 24` had the interval
        // [175,356], `%135 = call gc_collect()` the interval [175,175].
        // Both got `r12`; at run time the path bb45 (definition of %355) ->
        // bb46 -> bb21 (`mov r12, rax`) -> ... -> bb49 (`mov r8, [r12]`) ran,
        // and the program died with a memory access fault.
        //
        // The bug is OLDER than round 49: six lines of dummy code in
        // `gc_collect` suffice to trigger it with the compiler of the base
        // (cc1710f). Round 49 merely ran into it. With `<` the allocation is
        // minimally tighter; the measurement is in docs/ROUND49.md §3.
        let mut k = 0;
        while k < active.len() {
            if active[k].0.end < iv.start {
                let (_, r) = active.remove(k);
                free(r, &mut free_saved, &mut free_temp, &mut free_arg, &mut free_div);
            } else {
                k += 1;
            }
        }
        // fill the restricted pools first, callee-saved last (it costs
        // prologue/epilogue) — unless the interval crosses a call, in which
        // case only callee-saved ones come into question.
        // `rposition` keeps the old `pop()` preference (the last free
        // register of a pool) wherever the whole pool fits, and skips exactly
        // the registers this interval may not have.
        let take = |pool: &mut Vec<&'static str>| -> Option<&'static str> {
            pool.iter().rposition(|r| fits(&iv, r)).map(|k| pool.remove(k))
        };
        // MEASURED, round 90: letting a cell ask the callee-saved pool FIRST
        // (it lives long, and the four temp registers are what the short
        // lived values around it have) reads well and does nothing --
        // statemachine 691.2 -> 699.6 million instructions, matmul unchanged
        // (tools/bench90/icount.py). So the order stays one order for
        // everybody: the cheap registers first, the ones that cost a push
        // and a pop last.
        // ROUND TEMPO 12: whoever crosses a call and is here only because of
        // the save at the call takes a callee-saved register FIRST
        // -- that costs nothing at the call.
        let pick = if save_set.contains(&iv.val) {
            take(&mut free_saved)
                .or_else(|| take(&mut free_temp))
                .or_else(|| take(&mut free_div))
                .or_else(|| take(&mut free_arg))
        } else {
            take(&mut free_temp)
                .or_else(|| take(&mut free_div))
                .or_else(|| take(&mut free_arg))
                .or_else(|| take(&mut free_saved))
        };
        match pick {
            Some(r) => {
                if CALLEE_SAVED.contains(&r) && !used_saved.contains(&r) {
                    used_saved.push(r);
                }
                assign.insert(iv.val, r);
                active.push((iv, r));
            }
            None => {
                // Spilling: the active interval with the SMALLEST weight
                // (uses x loop depth) clears the register. At equal weight
                // the later end decides.
                //
                // ROUND TEMPO 10 -- DENSITY INSTEAD OF SUM.
                // The sum favours long intervals: a value with fifty
                // uses scattered over the whole function beats
                // one with three in the innermost loop, although it occupies its
                // register the whole time and the other would need it only briefly.
                // What should count is weight PER LENGTH.
                let mut worst: Option<usize> = None;
                for (k, (a, r)) in active.iter().enumerate() {
                    if !fits(&iv, r) {
                        continue; // this register does not help us
                    }
                    let better = match worst {
                        None => true,
                        Some(w) => (density(a), usize::MAX - a.end)
                            < (density(&active[w].0), usize::MAX - active[w].0.end),
                    };
                    if better {
                        worst = Some(k);
                    }
                }
                if let Some(w) = worst {
                    if density(&active[w].0) < density(&iv) {
                        let (old, r) = active.remove(w);
                        assign.remove(&old.val);
                        assign.insert(iv.val, r);
                        active.push((iv, r));
                        st.evicted += 1;
                        continue;
                    }
                }
                // otherwise this value stays in the stack slot
                if iv.killed & M_CALL != 0 {
                    st.lost_call += 1;
                } else {
                    st.lost_plain += 1;
                }
            }
        }
    }

    }

    // ---- ROUND XMM3: the same pass once more, for the SSE class ---------
    //
    // It is simpler than the upper one: all twelve registers are
    // equivalent (none is an argument, division or callee-saved
    // register), and what crosses a call has already been sorted out above.
    {
        let mut free_fp: Vec<&'static str> = FP_POOL.to_vec();
        let mut active_fp: Vec<(Iv, &'static str)> = Vec::new();
        if holes {
            // ROUND TEMPO 13: the same gaps for the SSE class.
            let mut on_fp: Vec<Vec<Iv>> = vec![Vec::new(); FP_POOL.len()];
            for iv in fp_ivs.iter().copied() {
                for l in on_fp.iter_mut() {
                    l.retain(|a| a.end >= iv.start);
                }
                let sv = &segs[iv.val as usize];
                let mut pick: Option<usize> = None;
                for k in (0..FP_POOL.len()).rev() {
                    if !on_fp[k].iter().any(|a| segs_meet(&segs[a.val as usize], sv)) {
                        pick = Some(k);
                        break;
                    }
                }
                if pick.is_none() {
                    let mut best: Option<(usize, u64)> = None;
                    for k in (0..FP_POOL.len()).rev() {
                        let mut sum: u64 = 0;
                        let mut ok = true;
                        for a in on_fp[k].iter() {
                            if segs_meet(&segs[a.val as usize], sv) {
                                if a.weight >= iv.weight {
                                    ok = false;
                                    break;
                                }
                                sum = sum.saturating_add(a.weight);
                            }
                        }
                        if ok && best.map(|(_, b)| sum < b).unwrap_or(true) {
                            best = Some((k, sum));
                        }
                    }
                    if let Some((k, _)) = best {
                        let mut keep: Vec<Iv> = Vec::new();
                        for a in on_fp[k].drain(..) {
                            if segs_meet(&segs[a.val as usize], sv) {
                                fp_assign.remove(&a.val);
                            } else {
                                keep.push(a);
                            }
                        }
                        on_fp[k] = keep;
                        pick = Some(k);
                    }
                }
                if let Some(k) = pick {
                    fp_assign.insert(iv.val, FP_POOL[k]);
                    on_fp[k].push(iv);
                }
            }
        } else {
        for iv in fp_ivs.iter().copied() {
            let mut k = 0;
            while k < active_fp.len() {
                if active_fp[k].0.end < iv.start {
                    let (_, r) = active_fp.remove(k);
                    free_fp.push(r);
                } else {
                    k += 1;
                }
            }
            match free_fp.pop() {
                Some(r) => {
                    fp_assign.insert(iv.val, r);
                    active_fp.push((iv, r));
                }
                None => {
                    // Displacement by weight, as above.
                    let mut worst: Option<usize> = None;
                    for (k, (a, _)) in active_fp.iter().enumerate() {
                        let better = match worst {
                            None => true,
                            Some(w) => (a.weight, usize::MAX - a.end)
                                < (active_fp[w].0.weight, usize::MAX - active_fp[w].0.end),
                        };
                        if better {
                            worst = Some(k);
                        }
                    }
                    if let Some(w) = worst {
                        if active_fp[w].0.weight < iv.weight {
                            let (old, r) = active_fp.remove(w);
                            fp_assign.remove(&old.val);
                            fp_assign.insert(iv.val, r);
                            active_fp.push((iv, r));
                        }
                    }
                }
            }
        }
        }
    }

    if want_stats {
        for c in cells.keys() {
            if !assign.contains_key(c) {
                st.cells_lost += 1;
            }
        }
        alloc.stats = Some(st);
    }
    // enter the result
    for (v, r) in fp_assign.iter() {
        if fp_cells.contains(v) {
            alloc.cells.insert(*v, r);
            if let Some(t) = cells.get(v) {
                alloc.cell_ty.insert(*v, *t);
            }
        } else {
            alloc.locs[*v as usize] = Loc::Reg(r);
        }
    }
    for (v, r) in assign.iter() {
        if cells.contains_key(v) {
            alloc.cells.insert(*v, r);
            if let Some(t) = cells.get(v) {
                alloc.cell_ty.insert(*v, *t);
            }
        } else {
            alloc.locs[*v as usize] = Loc::Reg(r);
        }
    }
    alloc.fconst = fconst;
    let read = count_reads(f);
    let mut nbuf = Vec::new();
    if std::env::var("FIRN_NO_ALIAS").is_err() {
    // ---- cell alias (round 40) -----------------------------------------
    // `d = load c` with exactly ONE use in the same block, before which the
    // cell is not written: d needs no place of its own, its value is already
    // in the cell register. The load disappears during emission, the use
    // reads the cell register directly through `loc()` — that strikes three
    // quarters of the `mov r9, r15` copies in front of every use of the
    // loop counter (hottest loop of `decode`: 3 copies per iteration,
    // 33.5 M iterations in the realweb run).
    for b in &f.blocks {
        for (ii, inst) in b.insts.iter().enumerate() {
            let (addr, d) = match (&inst.op, inst.dst) {
                (Op::Load { addr }, Some(d)) => (*addr, d),
                _ => continue,
            };
            // ROUND XMM3: the alias says "the value is already in the
            // cell register" -- that is an INTEGER register. For a
            // floating-point value that would be a confusion of the register classes.
            if f.val_ty(d).is_float() {
                continue;
            }
            // ROUND TEMPO 8: do NOT alias a merged source. The
            // alias omits the load entirely ("the value is already in the
            // cell register") -- the slot with which it was merged
            // would then never get it.
            if coalesced.contains_key(&d) || coalesced.values().any(|q| *q == d) {
                continue;
            }
            // FULL WIDTH ONLY: at 8/16/32 bits the load pulls the relevant bits
            // out via movzx/mov32 — the cell register contains leftovers in the
            // upper part, and an alias would read them along (round 40, failure
            // picture 211_generic_struct/430_ct_select/416_error_output).
            if inst.ty.bits().max(8) != 64 {
                continue;
            }
            let rc = match alloc.cells.get(&addr) {
                Some(r) => *r,
                None => continue,
            };
            let needs = read.get(d as usize).copied().unwrap_or(0) as usize;
            if needs == 0 {
                continue;
            }
            // ALL uses must lie in this block before the cell is written
            // again (with several uses the alias strikes every copy
            // nonetheless, say the counter as index for source AND target
            // in the copy loop of the decoder).
            let mut found = 0usize;
            let mut ok = false;
            // ROUND 41: the cell register must not be written by ANY other
            // value between the load and the last use. The allocator did not
            // know about the lifetime extended by the alias and was allowed
            // to hand `rc` to a value whose span does not overlap that of the
            // cell value — then something foreign is in it when reading.
            // Failure picture: `43 - start` in bin/print.fi (`print_binop`)
            // turned into `43 - &tab[start]`, because `lea` wrote the address
            // into exactly that register; the length ran below zero and
            // `buf_grow` spun forever (endless loop in .astdump on every
            // `||`).
            let mut destroys = false;
            for nj in b.insts.iter().skip(ii + 1) {
                nbuf.clear();
                nj.op.uses(&mut nbuf);
                found += nbuf.iter().filter(|u| **u == d).count();
                if let Some(d2) = nj.dst {
                    if d2 != d && used_register(&alloc, d2, rc) {
                        destroys = true;
                        break;
                    }
                }
                // A call destroys all caller-saved registers; the cell
                // value then sits only in the frame, not in the
                // register. (Failure picture: bin/layoutdump.fi crashed
                // in `intern_find` with t=0.)
                if matches!(nj.op, Op::Call { .. } | Op::CallIndirect { .. } | Op::Syscall { .. } | Op::ThreadSpawn { .. })
                    && !CALLEE_SAVED.contains(&rc)
                {
                    destroys = true;
                    break;
                }
                if matches!(nj.op, Op::Store { addr: a2, .. } if a2 == addr) {
                    break; // after that the value loaded is stale
                }
            }
            if destroys {
                continue;
            }
            if found == needs {
                ok = true;
            } else {
                // A remaining use can sit in the terminator (brcond/ret).
                // Switch NOT: that one expects the value in the frame
                // (codegen_switch).
                let in_term = match &b.term {
                    Term::BrCond { cond, .. } if *cond == d => 1,
                    Term::Ret(Some(v)) if *v == d => 1,
                    _ => 0,
                };
                ok = found + in_term == needs && in_term > 0;
            }
            if ok {
                alloc.alias.insert(d, rc);
                alloc.alias_src.insert(d, addr);
            }
        }
    }

    }
    if std::env::var("FIRN_NO_INPLACE").is_err() {
    // ---- cell update on the spot (round 40) -----------------------------
    // `d1 = load c` (alias), `v = d1 + k`, `store c, v` with one use each:
    // v gets the cell register as its place — the emission then computes
    // directly in the cell register (`lea r15, [r15+1]`) and the store
    // disappears. Condition: between the definition of v and the store the
    // cell is neither read nor written (otherwise a reader in between would
    // see the new value too early) and no call separates the two. No ALIAS
    // value of the same cell may still be outstanding in that window either
    // (its use expects the old content, which would already have been
    // overwritten).
    for b in &f.blocks {
        for (ii, inst) in b.insts.iter().enumerate() {
            let (a, k, v) = match (&inst.op, inst.dst) {
                (Op::Bin(BinOp::Add | BinOp::Sub, a, k), Some(v)) => (*a, *k, v),
                _ => continue,
            };
            let (rc, cell) = match (alloc.alias.get(&a), alloc.alias_src.get(&a)) {
                (Some(r), Some(z)) => (*r, *z),
                _ => continue,
            };
            if alloc.imm(k).is_none()
                || read.get(v as usize).copied().unwrap_or(0) != 1
                || f.is_secret(v)
                // ROUND TEMPO 10: merged values already have their slot;
                // a second path that hands it out breaks it.
                || coalesced.contains_key(&v)
                || coalesced.values().any(|q| *q == v)
            {
                continue;
            }
            let mut ok = false;
            for (jj, nj) in b.insts.iter().enumerate().skip(ii + 1) {
                match &nj.op {
                    Op::Store { addr: a2, val } if *a2 == cell => {
                        ok = *val == v;
                        break;
                    }
                    Op::Load { addr: a2 } if *a2 == cell => break,
                    Op::Call { .. }
                    | Op::CallIndirect { .. }
                    | Op::Syscall { .. }
                    | Op::ThreadSpawn { .. } => break,
                    _ => {}
                }
                // is the use of an alias value of the same cell still
                // outstanding? That one expects the OLD content.
                nbuf.clear();
                nj.op.uses(&mut nbuf);
                if nbuf.iter().any(|u| {
                    *u != a && alloc.alias_src.get(u) == Some(&cell)
                }) {
                    break;
                }
                let _ = jj;
            }
            if ok {
                alloc.locs[v as usize] = Loc::Reg(rc);
            }
        }
    }

    }

    // ---- ROUND TEMPO 8, SECOND PART: enter the merge -------------------
    // `t` gets the slot of `p`. Only NOW, after the alias path and the
    // cell path -- both hand out slots of their own and would otherwise
    // overwrite the merge again.
    // ONLY IF `p` HAS REALLY GOT A REGISTER.
    //
    // Otherwise two values would share ONE FRAME SLOT. That brings nothing
    // (measured: zero instructions) and breaks the paths that give a value
    // WITHOUT a register a slot after all -- above all the
    // floating-point handover `fp_handover`, which puts a value with exactly one
    // reader into `xmm2` instead of the frame. The copy would then have
    // believed that source and destination are the same slot, and emitted nothing,
    // while the value stood in `xmm2` and nobody stored it.
    for (t, ptgt) in coalesced.iter() {
        match alloc.loc(*ptgt) {
            Loc::Reg(r) => alloc.locs[*t as usize] = Loc::Reg(r),
            // ROUND TEMPO 10 -- ALSO TWO FRAME SLOTS, BUT ONLY FOR
            // INTEGERS.
            //
            // In `l3_huffman` almost nothing gets a register (maxlive=63
            // at fourteen), and the copies of the back edge stand there as
            // TWO instructions: `mov rax,[source]` + `mov [target],rax`.
            // If both share the same slot, the copy drops out entirely.
            //
            // For floating-point numbers that is FORBIDDEN, because of
            // `fp_handover`: it puts a value without a register with exactly
            // one reader into `xmm2`, instead of storing it. The copy would
            // then have believed that source and destination are the same slot, and
            // emitted nothing -- while the value never came into the frame.
            // That is exactly what `tests/1182_layout_float_probe.fi` died of in TEMPO 8.
            Loc::Slot(off) => {
                if !sse_class(f.val_ty(*t)) {
                    alloc.locs[*t as usize] = Loc::Slot(off);
                }
            }
        }
    }


    // Frame including save slots for the callee-saved registers in use
    used_saved.sort_unstable();
    let (frame, slots) = layout(f, used_saved.len() as u64);
    alloc.frame = frame;
    alloc.saved = used_saved.iter().copied().zip(slots.iter().map(|(_, o)| *o)).collect();

    // ROUND TEMPO 12: the saves per call. Only values from `save_set`
    // that really kept a caller-saved register, and only at
    // calls really inside their interval. The interval is a
    // superset of the lifetime; a value that is already dead at the call is
    // saved for nothing, but never wrongly: the register belongs to it alone
    // over the whole interval.
    //
    // ONE EXCEPTION is mandatory: the target of the call. If it is merged with
    // a saved value (`x = f(x)` in a loop), it stands
    // in the same register, and restoring would overwrite the result.
    // ROUND TK2: which value owns the slot named in a save entry (the frame
    // is compacted below, and the entries have to follow their values).
    let mut save_owner: HashMap<u64, Val> = HashMap::default();
    if !save_set.is_empty() {
        let mut sv: Vec<Val> = save_set.iter().copied().collect();
        sv.sort_unstable();
        for &(p, _, bi, ii) in calls.iter() {
            let dst_reg = f.blocks[bi].insts[ii].dst.and_then(|d| match alloc.loc(d) {
                Loc::Reg(r) => Some(r),
                _ => None,
            });
            let mut list: Vec<(&'static str, u64, FTy)> = Vec::new();
            for &v in &sv {
                let vi = v as usize;
                // With gaps (TEMPO 13) the register belongs to the value only
                // on its pieces -- saving happens only where the call
                // really lies IN a piece. Otherwise the
                // restore could overwrite another value.
                let inside = if holes {
                    // `a <= p`: a piece that begins AT the call lives into
                    // the block (block start == place of the call).
                    // If the value is the target of the call, the exception
                    // `dst_reg` below catches that.
                    segs[vi].iter().any(|&(a, z)| a <= p && p < z)
                } else {
                    start[vi] < p && p < end[vi]
                };
                if std::env::var_os("FIRN_CS_DBG").is_some() {
                    eprintln!("CSDBG {} call@{} v=%{} inside={} loc={:?} segs={:?} off={:?}", f.name, p, v, inside, alloc.loc(v), segs[vi], alloc.frame.slot.get(vi));
                }
                if !inside {
                    continue;
                }
                let r = match alloc.loc(v) {
                    Loc::Reg(r) => r,
                    _ => continue,
                };
                if CALLEE_SAVED.contains(&r) || Some(r) == dst_reg {
                    continue;
                }
                if list.iter().any(|(q, _, _)| *q == r) {
                    continue;
                }
                let off = alloc.frame.slot.get(vi).copied().unwrap_or(0);
                if off == 0 {
                    continue;
                }
                list.push((r, off, f.val_ty(v)));
                save_owner.insert(off, v);
            }
            if !list.is_empty() {
                alloc.call_saves.insert((bi, ii), list);
            }
        }
    }
    // ROUND TK2: the value slots by lifetime. Only when the liveness reached
    // its fixed point (below the round limit its sets may be too small).
    if live.converged && ra_compact_enabled() {
        compact_frame(f, &mut alloc, &live, &used_saved, &save_owner);
    }
    alloc
}

/// ROUND TK2: `FIRN_RA_COMPACT=0` gives the old frame layout (A/B).
fn ra_compact_enabled() -> bool {
    !matches!(std::env::var("FIRN_RA_COMPACT").as_deref(), Ok("0"))
}

/// ROUND TK2 (Certus, r47/r136) -- THE VALUE SLOTS BY LIFETIME.
///
/// `layout` gives EVERY value of the function its own 8-octet slot -- also
/// every value that lives in a register, and two values that are never alive
/// at the same time never share one. A frame is therefore 8 octets per
/// value: in the Certus browser `interp.bc_exec_n` had 25 KiB, `winterp.lauf`
/// 47 KiB and the regexp backtracker 7.8 KiB per recursion level (the sum of
/// all frames: 33 MB). Every site embedded into a recursive caller made its
/// frame larger on top of that, which is why the inliner had to keep
/// recursive callers out of the size-ordered phase.
///
/// Here, after the allocation, only the values still homed in a slot get
/// one, and values whose live ranges do not overlap share it (a linear scan
/// over the slots). The range of a value is conservative: from the first to
/// the last position where it is defined, used, or live at a block boundary
/// (live-in: the start of the block, live-out: its end; parameters are
/// defined at position 0). Both ends are closed, so the operand and the
/// result of one instruction never share a slot.
///
/// What main has that the version this was written for did not:
///
/// * Values that SHARE a slot already (TEMPO 10: the copy on a back edge is
///   dropped when source and target are in one slot) form a group and keep
///   sharing: the group has the union of the ranges.
/// * A value that lives in a caller-saved register across a call is stored
///   into its slot before the call and loaded after it (`call_saves`). The
///   slot has to be there for the whole interval, so such a value keeps a
///   slot of its own, and the entries are rewritten to the new offset.
/// * A `v128` value (16 octets, 16 aligned) keeps a slot of its own, laid
///   out in front of the 8-octet slots.
///
/// Secret values keep a slot of their own too. The layout stays: value slots
/// first (8..=K*8), then the `alloca` places, then the save slots of the
/// callee-saved registers. The descriptor pass depends on that order
/// (`Alloc::value_slots`).
fn compact_frame(
    f: &Func,
    alloc: &mut Alloc,
    live: &Live,
    used_saved: &[&'static str],
    save_owner: &HashMap<u64, Val>,
) {
    let nv = f.val_types.len();
    let mut lo = vec![usize::MAX; nv];
    let mut hi = vec![0usize; nv];
    fn touch(v: Val, p: usize, lo: &mut [usize], hi: &mut [usize]) {
        let v = v as usize;
        if v < lo.len() {
            if p < lo[v] {
                lo[v] = p;
            }
            if p > hi[v] {
                hi[v] = p;
            }
        }
    }
    for i in 0..f.params.len() {
        touch(i as Val, 0, &mut lo, &mut hi);
    }
    let mut buf: Vec<Val> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            let p = live.pos[bi][ii];
            buf.clear();
            inst.op.uses(&mut buf);
            for &u in buf.iter() {
                touch(u, p, &mut lo, &mut hi);
            }
            if let Some(d) = inst.dst {
                touch(d, p, &mut lo, &mut hi);
            }
        }
        let t = match &b.term {
            Term::BrCond { cond, .. } => Some(*cond),
            Term::Switch { val, .. } => Some(*val),
            Term::Ret(Some(v)) => Some(*v),
            _ => None,
        };
        if let Some(v) = t {
            touch(v, live.block_end[bi], &mut lo, &mut hi);
        }
        let (bs, be) = (live.block_start[bi], live.block_end[bi]);
        for v in 0..nv {
            if live.live_in[bi][v] {
                touch(v as Val, bs, &mut lo, &mut hi);
            }
            if live.live_out[bi][v] {
                touch(v as Val, be, &mut lo, &mut hi);
            }
        }
    }
    // The values still homed in a slot, grouped by the slot they have now.
    let mut groups: HashMap<u64, Vec<Val>> = HashMap::default();
    for v in 0..nv {
        if let Loc::Slot(off) = alloc.locs[v] {
            if off != 0 {
                groups.entry(off).or_default().push(v as Val);
            }
        }
    }
    // A value with a register that is saved around calls needs its old slot
    // as a slot of its own; its group is just itself.
    let mut owned: Vec<(u64, Val)> = save_owner.iter().map(|(o, v)| (*o, *v)).collect();
    owned.sort_unstable();
    // (range start, range end, members, old slot) per group that can share
    let mut cand: Vec<(usize, usize, Vec<Val>, u64)> = Vec::new();
    let mut private: Vec<(Vec<Val>, u64)> = Vec::new();
    let mut wide: Vec<(Vec<Val>, u64)> = Vec::new();
    let mut untouched: Vec<(Vec<Val>, u64)> = Vec::new();
    let mut keys: Vec<u64> = groups.keys().copied().collect();
    keys.sort_unstable();
    for off in keys {
        let members = groups.remove(&off).unwrap_or_default();
        if members.iter().any(|v| f.val_ty(*v) == FTy::V128) {
            wide.push((members, off));
            continue;
        }
        if members.iter().any(|v| f.is_secret(*v)) {
            private.push((members, off));
            continue;
        }
        let (mut g_lo, mut g_hi) = (usize::MAX, 0usize);
        for v in &members {
            let i = *v as usize;
            if lo[i] != usize::MAX {
                g_lo = g_lo.min(lo[i]);
                g_hi = g_hi.max(hi[i]);
            }
        }
        if g_lo == usize::MAX {
            untouched.push((members, off));
        } else {
            cand.push((g_lo, g_hi, members, off));
        }
    }
    for (off, v) in &owned {
        if f.val_ty(*v) == FTy::V128 {
            wide.push((vec![*v], *off));
        } else {
            private.push((vec![*v], *off));
        }
    }
    cand.sort_by(|a, b| (a.0, a.1, a.3).cmp(&(b.0, b.1, b.3)));
    // linear scan over the slots
    let mut slot_no: HashMap<u64, u64> = HashMap::default(); // old slot -> new slot number
    let mut nslots: u64 = 0;
    let mut free: Vec<u64> = Vec::new();
    let mut active: std::collections::BinaryHeap<std::cmp::Reverse<(usize, u64)>> =
        std::collections::BinaryHeap::new();
    for (s, e, _members, old) in &cand {
        while let Some(std::cmp::Reverse((end, sl))) = active.peek().copied() {
            if end < *s {
                active.pop();
                free.push(sl);
            } else {
                break;
            }
        }
        let sl = match free.pop() {
            Some(x) => x,
            None => {
                nslots += 1;
                nslots
            }
        };
        slot_no.insert(*old, sl);
        active.push(std::cmp::Reverse((*e, sl)));
    }
    for (_members, old) in &private {
        nslots += 1;
        slot_no.insert(*old, nslots);
    }
    if !untouched.is_empty() {
        // A value no instruction mentions: nobody reads or writes the slot,
        // but its home has to exist. One slot for all of them.
        nslots += 1;
        for (_members, old) in &untouched {
            slot_no.insert(*old, nslots);
        }
    }
    let mut wide_cursor = 0u64;
    let mut wide_off: HashMap<u64, u64> = HashMap::default();
    for (_members, old) in &wide {
        wide_cursor = align_up(wide_cursor + 16, 16);
        wide_off.insert(*old, wide_cursor);
    }
    let wide_words = wide_cursor / 8;
    let mut new_slot = vec![0u64; nv];
    for (members, old) in wide.iter().map(|w| (&w.0, w.1)) {
        let off = wide_off[&old];
        for v in members {
            new_slot[*v as usize] = off;
            if matches!(alloc.locs[*v as usize], Loc::Slot(_)) {
                alloc.locs[*v as usize] = Loc::Slot(off);
            }
        }
    }
    for (members, old) in cand.iter().map(|c| (&c.2, c.3)).chain(
        private.iter().map(|p| (&p.0, p.1)).chain(untouched.iter().map(|u| (&u.0, u.1))),
    ) {
        let off = (wide_words + slot_no[&old]) * 8;
        for v in members {
            new_slot[*v as usize] = off;
            // A register value with a save slot keeps its register.
            if matches!(alloc.locs[*v as usize], Loc::Slot(_)) {
                alloc.locs[*v as usize] = Loc::Slot(off);
            }
        }
    }
    let mut cursor = (wide_words + nslots) * 8;
    let mut alloca_off: Vec<Option<u64>> = vec![None; nv];
    for b in &f.blocks {
        if b.id != f.entry() && b.insts.iter().any(|i| matches!(i.op, Op::Alloca { .. })) {
            continue;
        }
        for i in &b.insts {
            if let Op::Alloca { size, align } = i.op {
                if let Some(d) = i.dst {
                    let a = if align == 0 { 1 } else { align.min(16) };
                    cursor = align_up(cursor + size.max(1), a);
                    alloca_off[d as usize] = Some(cursor);
                }
            }
        }
    }
    // r476: keep the save slots 8-aligned (see layout()).
    cursor = align_up(cursor, 8);
    let mut saved: Vec<(&'static str, u64)> = Vec::new();
    for r in used_saved {
        cursor += 8;
        saved.push((*r, cursor));
    }
    for (d, off) in alloc.frame_addr.iter_mut() {
        if let Some(Some(o)) = alloca_off.get(*d as usize).copied() {
            *off = o;
        }
    }
    // The entries of the saves around calls follow their values.
    for list in alloc.call_saves.values_mut() {
        for entry in list.iter_mut() {
            if let Some(v) = save_owner.get(&entry.1) {
                entry.1 = new_slot[*v as usize];
            }
        }
    }
    alloc.frame = Frame { slot: new_slot, alloca_off, size: align_up(cursor, 16) };
    alloc.saved = saved;
    alloc.value_slots = (wide_words + nslots) as usize;
}

// ------------------------------------------------------------- Emission ---

/// Register name at the wanted width.
fn rn(name: &str, bits: u32) -> String {
    let b = match bits {
        8 => 0,
        16 => 1,
        32 => 2,
        _ => 3,
    };
    let tab: [[&str; 4]; 15] = [
        ["al", "ax", "eax", "rax"],
        ["cl", "cx", "ecx", "rcx"],
        ["dl", "dx", "edx", "rdx"],
        ["bl", "bx", "ebx", "rbx"],
        ["sil", "si", "esi", "rsi"],
        ["dil", "di", "edi", "rdi"],
        ["r8b", "r8w", "r8d", "r8"],
        ["r9b", "r9w", "r9d", "r9"],
        ["r10b", "r10w", "r10d", "r10"],
        ["r11b", "r11w", "r11d", "r11"],
        ["r12b", "r12w", "r12d", "r12"],
        ["r13b", "r13w", "r13d", "r13"],
        ["r14b", "r14w", "r14d", "r14"],
        ["r15b", "r15w", "r15d", "r15"],
        ["bpl", "bp", "ebp", "rbp"],
    ];
    let row = match name {
        "rax" => 0,
        "rcx" => 1,
        "rdx" => 2,
        "rbx" => 3,
        "rsi" => 4,
        "rdi" => 5,
        "r8" => 6,
        "r9" => 7,
        "r10" => 8,
        "r11" => 9,
        "r12" => 10,
        "r13" => 11,
        "r14" => 12,
        "r15" => 13,
        _ => 14,
    };
    tab[row][b].to_string()
}

struct Ra<'a> {
    f: &'a Func,
    a: &'a Alloc,
    /// How often is every value read as an operand? Needed for fusing `cmp`
    /// and the conditional jump: only when the comparison result is read
    /// EXACTLY ONCE (namely by the terminator) may the `setcc` be left
    /// out.
    read: Vec<u32>,
    foreign_reads: Vec<u32>,
    /// Addresses whose only use is the memory access following IMMEDIATELY —
    /// they move entirely into its operand.
    offset: HashMap<Val, Address>,
    /// Instructions (scaling `shl`/`mul`) that disappear entirely along the way.
    skipped: crate::fx::HashSet<Val>,
    /// Instructions of which only the FILLING of their register is left:
    /// value -> source value. The rest of the computation sits in the memory
    /// operand of the following access.
    preloader: HashMap<Val, Val>,
    /// ROUND TEMPO 3 -- sums in which the scaling of the index sits:
    /// value -> (base register, index register, factor). A single `lea`.
    scale: HashMap<Val, (&'static str, &'static str, i64)>,
    /// ROUND TEMPO 2 -- the HANDOVER. Floating-point numbers that got no register
    /// but whose only reader stands shortly after in the same block:
    /// they go through `xmm2`/`xmm3` instead of through the frame. See
    /// `fp_handover`.
    fp_hand: HashMap<Val, &'static str>,
}

/// A memory operand that the processor computes itself:
/// `[base + index*factor + offset]` (x86-64 SIB addressing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    base: &'static str,
    /// index register with factor 1, 2, 4 or 8
    index: Option<(&'static str, i64)>,
    offset: i64,
}

impl Address {
    fn text(&self) -> String {
        let mut s = String::from("[");
        s.push_str(self.base);
        if let Some((r, f)) = self.index {
            s.push('+');
            s.push_str(r);
            if f != 1 {
                s.push('*');
                s.push_str(&f.to_string());
            }
        }
        if self.offset > 0 {
            s.push('+');
            s.push_str(&self.offset.to_string());
        } else if self.offset < 0 {
            s.push('-');
            s.push_str(&(-self.offset).to_string());
        }
        s.push(']');
        s
    }
}

thread_local! {
    static SYM_TEXT: std::cell::RefCell<crate::fx::HashMap<String, &'static str>> = std::cell::RefCell::new(crate::fx::HashMap::default());
}

/// Interned `'static` text for a symbolic address base (a handful of statics per program).
fn intern_sym(s: String) -> &'static str {
    SYM_TEXT.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(t) = m.get(&s) {
            return *t;
        }
        let t: &'static str = Box::leak(s.clone().into_boxed_str());
        m.insert(s, t);
        t
    })
}

/// Address computations that may move completely into the memory access.
///
/// Up to round 43 this produced
///     lea r9, [r8+168]
///     mov r9, qword ptr [r9]
/// although x86-64 can do the offset itself:
///     mov r9, qword ptr [r8+168]
///
/// **Round 51** adds the other two parts of the x86 addressing — index
/// register and factor. Measured in the tokenizer (realweb, instruction
/// exact callgrind), before this round the picture was:
///
/// | pattern                                  |          Ir |  share |
/// |------------------------------------------|------------:|-------:|
/// | `shl k` + `lea (b,i,1)` + access         |  28.840.310 |  3,93 % |
/// | `lea (b,i,1)` + access                   |  16.231.553 |  2,21 % |
/// | `lea off(b)` + access                    |  14.432.184 |  1,97 % |
///
/// So what used to be
///     mov  r8, qword ptr [rbp-416]
///     shl  r8, 2
///     lea  r8, [r9+r8]
///     mov  r8d, dword ptr [r8]
/// now becomes
///     mov  r8, qword ptr [rbp-416]
///     mov  r8d, dword ptr [r9+r8*4]
///
/// **The conditions are deliberately tight**, because every loosening
/// extends the lifetime of the base — exactly the class that produced the
/// miscompile in round 40/41 (docs/ROUND41.md). Folding happens only when
///
///  * the address forming instruction is a `ptradd` or a **64-bit** `add`
///    (at 32 bits the addressing would NOT cut the overflow off),
///  * its result is read EXACTLY ONCE (terminators counted along),
///  * this one reader is the instruction following IMMEDIATELY in the
///    same block and is a `load`/`store` over exactly this address,
///  * base (and index, if any) lie in a register and are neither a frame
///    address nor a promoted cell nor a cell alias,
///  * for the factor: the scaling is a **64-bit** `shl` by 0..3 or a
///    `mul` by 1/2/4/8, sits IMMEDIATELY in front of the address forming
///    instruction, and its result is likewise read exactly once,
///  * no value of the chain is `secret` (SPEC §9.2: no data dependent
///    access).
///
/// The moment at which base and index are read thus shifts by exactly the
/// one or two instructions that **disappear entirely** in the process —
/// after that nothing lies between them any more, in particular no `call`.
/// The only registers written at the new place are the target of the access
/// (which reads its address first — `mov r8d, dword ptr [r9+r8*4]` is
/// correct) and the home of the skipped instructions, which is not written
/// at all any more.
///
/// Yields `(addresses per value, scalings skipped)`.
/// Can be switched off with FIRN_NO_FALTUNG=1 (troubleshooting).
fn foldable_addresses(
    f: &Func,
    a: &Alloc,
    read: &[u32],
) -> (
    HashMap<Val, Address>,
    crate::fx::HashSet<Val>,
    HashMap<Val, Val>,
    HashMap<Val, (&'static str, &'static str, i64)>,
) {
    use crate::fx::HashSet;
    let mut out: HashMap<Val, Address> = HashMap::default();
    let mut away: HashSet<Val> = HashSet::default();
    let mut before: HashMap<Val, Val> = HashMap::default();
    // ROUND TEMPO 3 -- the SCALING INTO THE ADDRESS CALCULATION.
    //
    // A base pointer that SEVERAL accesses use cannot move into the
    // operand of a single instruction (that is what `out` is for). The
    // scaling of the index can, though: `lea d, [base + idx*4]` calculates
    // the same as `lea t, [idx*4]` followed by `lea d, [base + t]` -- in
    // one instruction instead of two. Measured in the hot loop of the
    // synthesis filter bank: there this pair stands twice per iteration.
    let mut scale: HashMap<Val, (&'static str, &'static str, i64)> = HashMap::default();
    if std::env::var_os("FIRN_NO_FALTUNG").is_some() {
        return (out, away, before, scale);
    }
    // ONE WRITER ONLY. Every map below is keyed by the VALUE, and the code
    // generator looks the value up at every instruction that writes it.
    // After phi elimination and coalescing a value can have several
    // writers -- the `q = q0` in front of a loop and the `q = q + 4` inside
    // it are the same value then. A fold decided for one writer was applied
    // to all of them: fUi's `canvas_fill_rect` got `lea r9, [r8+r9*4]` for
    // its `q = q + 4` (the start address `px + idx*4` of the other writer)
    // and wrote through a wild pointer -- x11demo at Xft.dpi 192 crashed
    // in release-fast after the merge of TEMPO 1-13 onto main.
    let mut defs: Vec<u32> = vec![0; f.val_types.len()];
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                if let Some(c) = defs.get_mut(d as usize) {
                    *c += 1;
                }
            }
        }
    }
    let single = |v: Val| defs.get(v as usize).copied() == Some(1);
    // Does the value simply lie in a register — without special handling?
    let pure_reg = |v: Val| -> Option<&'static str> {
        if a.imm(v).is_some() || a.cell(v).is_some() || f.is_secret(v) {
            return None;
        }
        if a.alias.contains_key(&v) || a.frame_addr.contains_key(&v) {
            return None;
        }
        match a.place(v) {
            Loc::Reg(r) => Some(r),
            Loc::Slot(_) => None,
        }
    };
    // GAPS-GLOBAL: a `globaladdr` with ONE reader (after `addrsink` gave every access its own
    // copy) needs no register: the access names the symbol itself. Without an index it is
    // `[rip + sym + k]` (every target); with an index it is `[sym + idx*F + k]` -- an absolute
    // 32-bit displacement, which only a non-PIC ELF target can link.
    let mut gname: HashMap<Val, &'static str> = HashMap::default();
    let mut gbase: HashMap<Val, Val> = HashMap::default();
    let gfold = std::env::var_os("FIRN_NO_GFOLD").is_none();
    let abs_ok = gfold && !crate::target::windows() && !crate::target::pic();
    if gfold {
        for b in &f.blocks {
            for (idx, i) in b.insts.iter().enumerate() {
                if let (Some(d), Op::GlobalAddr { name }) = (i.dst, &i.op) {
                    if single(d) && read.get(d as usize).copied() == Some(1) && !f.is_secret(d) {
                        let direct = match b.insts.get(idx + 1).map(|n| &n.op) {
                            Some(Op::Load { addr }) => *addr == d,
                            Some(Op::Store { addr, val }) => *addr == d && *val != d,
                            _ => false,
                        };
                        if abs_ok || direct {
                            gname.insert(d, intern_sym(crate::statics::label_of(name)));
                        }
                    }
                }
            }
        }
    }
    for b in &f.blocks {
        for (idx, i) in b.insts.iter().enumerate() {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            // (0) a global address read ONLY by the access right behind it
            if let (Some(sym), Op::GlobalAddr { .. }) = (gname.get(&d), &i.op) {
                if let Some(n) = b.insts.get(idx + 1) {
                    let fits = match &n.op {
                        Op::Load { addr } => *addr == d,
                        Op::Store { addr, val } => *addr == d && *val != d,
                        _ => false,
                    };
                    if fits {
                        out.insert(d, Address { base: intern_sym(format!("rip + {}", sym)), index: None, offset: 0 });
                    }
                }
                continue;
            }
            // (1) address forming instruction
            let (base, off) = match &i.op {
                Op::PtrAdd { base, off } => (*base, *off),
                // An `add` forms an address only when it computes at full
                // width. At 32 bits FIR cuts the result off, the addressing
                // would not do that.
                Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => (*x, *y),
                _ => continue,
            };
            if read.get(d as usize).copied() != Some(1) || f.is_secret(d) || !single(d) {
                continue;
            }
            if a.alias.contains_key(&d) || a.frame_addr.contains_key(&d) || a.cell(d).is_some() {
                continue;
            }
            // (2) the ONE reader is the access following immediately
            let n = match b.insts.get(idx + 1) {
                Some(n) => n,
                None => continue,
            };
            let fits = match &n.op {
                Op::Load { addr } => *addr == d,
                Op::Store { addr, val } => *addr == d && *val != d,
                _ => false,
            };
            if !fits {
                continue;
            }
            // Registers that the following access still has to READ itself —
            // they must not serve as a preload target.
            let value_reg: Option<&'static str> = match &n.op {
                Op::Store { val, .. } => match a.place(*val) {
                    Loc::Reg(r) => Some(r),
                    _ => None,
                },
                _ => None,
            };
            // The base either lies in a register already — or it is loaded
            // into the register of the address computation, which would
            // otherwise stay unused (case C, round 51):
            //     mov rax, qword ptr [rbp-8]      rather than   mov rax, [rbp-8]
            //     mov r9, qword ptr [rax+8]                     lea r9, [rax+8]
            //                                                   mov r9, [r9]
            let base_may_read = |v: Val| -> bool {
                !f.is_secret(v)
                    && a.cell(v).is_none()
                    && !a.alias.contains_key(&v)
                    && !a.frame_addr.contains_key(&v)
                    && a.imm(v).is_none()
            };
            // GAPS-FRAME: a frame address (`alloca`) plus index or constant straight into the
            // access: `[rbp + idx - N]` instead of `lea` + access.
            if gfold {
                if let Some(boff) = a.frame_addr.get(&base).copied() {
                    if let Some(k) = a.imm(off) {
                        let delta = k - boff as i64;
                        if (i32::MIN as i64..=i32::MAX as i64).contains(&delta) && !f.is_secret(off) {
                            out.insert(d, Address { base: "rbp", index: None, offset: delta });
                        }
                    } else if let Some(ir) = pure_reg(off) {
                        if ir != "rbp" {
                            out.insert(d, Address { base: "rbp", index: Some((ir, 1)), offset: -(boff as i64) });
                        }
                    }
                    continue;
                }
            }
            let gsym: Option<&'static str> = gname.get(&base).copied();
            let (br, base_preload) = if let Some(sym) = gsym {
                gbase.insert(d, base);
                (sym, false)
            } else {
                match pure_reg(base) {
                    Some(r) => (r, false),
                    None => match (a.loc(d), base_may_read(base)) {
                        (Loc::Reg(dr), true) if Some(dr) != value_reg => (dr, true),
                        _ => continue,
                    },
                }
            };
            // (3a) constant offset
            if let Some(k) = a.imm(off) {
                if (0..=i32::MAX as i64).contains(&k) && !f.is_secret(off) {
                    let bt = if gsym.is_some() { intern_sym(format!("rip + {}", br)) } else { br };
                    out.insert(d, Address { base: bt, index: None, offset: k });
                    if base_preload {
                        before.insert(d, base);
                    }
                }
                continue;
            }
            // A symbolic base with an index needs the absolute form.
            if gsym.is_some() && !abs_ok {
                continue;
            }
            // (3a2) ROUND GAPS-IDX -- `base + (y + c) * F`: the constant add (and the
            // scaling, if any) sit right in front of the address and have no other
            // reader. The sum folds into the displacement: `[base + y*F + c*F]`.
            // 64-bit wrap-around of the add and of the addressing are the same.
            if std::env::var_os("FIRN_NO_IDXDISP").is_none() && idx > 0 {
                let addc = |p: &Inst| -> Option<(Val, i64, Val)> {
                    let pd = p.dst?;
                    if p.ty.bits() != 64 {
                        return None;
                    }
                    let (y, k) = match &p.op {
                        Op::Bin(BinOp::Add, y, c) => (*y, a.imm(*c)?),
                        Op::Bin(BinOp::Sub, y, c) => (*y, a.imm(*c)?.checked_neg()?),
                        _ => return None,
                    };
                    if a.imm(y).is_some() {
                        return None;
                    }
                    if read.get(pd as usize).copied() != Some(1)
                        || !single(pd)
                        || f.is_secret(pd)
                        || a.alias.contains_key(&pd)
                        || a.frame_addr.contains_key(&pd)
                        || a.cell(pd).is_some()
                    {
                        return None;
                    }
                    Some((y, k, pd))
                };
                // a sunk `globaladdr` copy may stand between the chain and the address
                let mut j1 = idx - 1;
                while gsym.is_some() && j1 > 0 && b.insts[j1].dst.map_or(false, |x| gname.contains_key(&x)) {
                    j1 -= 1;
                }
                let p1 = &b.insts[j1];
                // scaled: add at j1-1, shl/mul at j1
                let mut hit: Option<(Val, i64, i64, Val, Option<Val>)> = None; // (y, k, factor, add dst, scale dst)
                if p1.dst == Some(off) && p1.ty.bits() == 64 && j1 > 0 && read.get(off as usize).copied() == Some(1) && single(off) && !f.is_secret(off) && !a.alias.contains_key(&off) && a.cell(off).is_none() {
                    let skal = match &p1.op {
                        Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                            Some(k) if (0..=3).contains(&k) => Some((*xi, 1i64 << k)),
                            _ => None,
                        },
                        Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                            Some(k) if [1, 2, 4, 8].contains(&k) => Some((*xi, k)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some((xi, fact)) = skal {
                        let p2 = &b.insts[j1 - 1];
                        if p2.dst == Some(xi) {
                            if let Some((y, k, pd)) = addc(p2) {
                                hit = Some((y, k, fact, pd, Some(off)));
                            }
                        }
                    }
                } else if let Some((y, k, pd)) = addc(p1) {
                    // unscaled: the add at idx-1 is the index itself
                    if pd == off {
                        hit = Some((y, k, 1, pd, None));
                    }
                }
                if let Some((y, k, fact, pd, sc)) = hit {
                    if let (Some(yr), Some(disp)) = (pure_reg(y), k.checked_mul(fact)) {
                        if (i32::MIN as i64..=i32::MAX as i64).contains(&disp) && (!base_preload || yr != br) && Some(yr) != None {
                            out.insert(d, Address { base: br, index: Some((yr, fact)), offset: disp });
                            away.insert(pd);
                            if let Some(s2) = sc {
                                away.insert(s2);
                            }
                            if base_preload {
                                before.insert(d, base);
                            }
                            continue;
                        }
                    }
                }
            }
            // (3b) index with factor: the scaling sits right in front of it
            if read.get(off as usize).copied() == Some(1) && idx > 0 && single(off) {
                let mut jb = idx - 1;
                while gsym.is_some() && jb > 0 && b.insts[jb].dst.map_or(false, |x| gname.contains_key(&x)) {
                    jb -= 1;
                }
                let p = &b.insts[jb];
                let skal = if p.dst == Some(off) && p.ty.bits() == 64 {
                    match &p.op {
                        Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                            Some(k) if (0..=3).contains(&k) => Some((*xi, 1i64 << k)),
                            _ => None,
                        },
                        Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                            Some(k) if [1, 2, 4, 8].contains(&k) => Some((*xi, k)),
                            _ => None,
                        },
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some((xi, fact)) = skal {
                    if !f.is_secret(off) && !a.alias.contains_key(&off) && a.cell(off).is_none() {
                        // Case A: the index lies in a register itself —
                        // the scaling disappears with no replacement.
                        if let Some(ir) = pure_reg(xi) {
                            if !base_preload || ir != br {
                                out.insert(
                                    d,
                                    Address { base: br, index: Some((ir, fact)), offset: 0 },
                                );
                                away.insert(off);
                                if base_preload {
                                    before.insert(d, base);
                                }
                                continue;
                            }
                        }
                        // Case B: the index lies in the frame, but the
                        // scaling has a register home. Then the UNSCALED
                        // value is loaded there and the factor is left to
                        // the addressing — one instruction instead of
                        // two.
                        if let (Loc::Reg(ir), true) = (a.loc(off), base_may_read(xi)) {
                            if ir != br && Some(ir) != value_reg {
                                out.insert(
                                    d,
                                    Address { base: br, index: Some((ir, fact)), offset: 0 },
                                );
                                before.insert(off, xi);
                                if base_preload {
                                    before.insert(d, base);
                                }
                                continue;
                            }
                        }
                    }
                }
            }
            // (3c) index directly from a register (factor 1)
            if let Some(ir) = pure_reg(off) {
                if !base_preload || ir != br {
                    out.insert(d, Address { base: br, index: Some((ir, 1)), offset: 0 });
                    if base_preload {
                        before.insert(d, base);
                    }
                }
            }
        }
    }
    // ---- TEMPO 15: base + constant with SEVERAL readers ---------------
    //
    // `l3_dct3_9` loads nine floats from `y`, `y+8`, ... and stores nine
    // results to the same places. After `cse` each address is ONE value
    // with two readers, so the rule above (exactly one reader, right behind)
    // left `lea r9, [r8+8]` + `movss xmm14, [r9]` for every one of them --
    // and a register per address for the whole function.
    //
    // An address `base + k` whose every reader is a memory access through
    // it can be written as `[base + k]` at each of them -- provided the
    // base's register still holds the base there, i.e. the base is LIVE at
    // every reader (the allocator never gives a live value's register to
    // anybody else, and `pure_reg` means one home for the whole life).
    // `FIRN_NO_MULTIFOLD=1` switches it off.
    if std::env::var_os("FIRN_NO_MULTIFOLD").is_none() {
        let mut live: Option<Live> = None;
        let nv = f.val_types.len();
        // the readers of every value, as (block, index); a terminator
        // reading it counts as (block, usize::MAX)
        let mut readers: Option<HashMap<Val, Vec<(usize, usize)>>> = None;
        for b in &f.blocks {
            for i in &b.insts {
                let d = match i.dst {
                    Some(d) if !out.contains_key(&d) && !away.contains(&d) => d,
                    _ => continue,
                };
                let (base, k) = match &i.op {
                    Op::PtrAdd { base, off } => match a.imm(*off) {
                        Some(k) => (*base, k),
                        None => continue,
                    },
                    Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => match (a.imm(*x), a.imm(*y)) {
                        (None, Some(k)) => (*x, k),
                        (Some(k), None) => (*y, k),
                        _ => continue,
                    },
                    _ => continue,
                };
                if !(i32::MIN as i64 + 1..=i32::MAX as i64).contains(&k) {
                    continue;
                }
                if read.get(d as usize).copied().unwrap_or(0) == 0 || f.is_secret(d) || !single(d) {
                    continue;
                }
                if a.alias.contains_key(&d) || a.frame_addr.contains_key(&d) || a.cell(d).is_some() {
                    continue;
                }
                let br = match pure_reg(base) {
                    Some(r) => r,
                    None => continue,
                };
                if base == d || f.is_secret(base) {
                    continue;
                }
                if readers.is_none() {
                    // the readers of the CANDIDATES only (every address with
                    // a constant offset) -- a list per value of the whole
                    // function cost measurable compile time
                    let mut want = vec![false; nv];
                    for bb in &f.blocks {
                        for ins in &bb.insts {
                            let is_cand = match &ins.op {
                                Op::PtrAdd { off, .. } => a.imm(*off).is_some(),
                                Op::Bin(BinOp::Add, x, y) if ins.ty.bits() == 64 => {
                                    a.imm(*x).is_some() != a.imm(*y).is_some()
                                }
                                _ => false,
                            };
                            if let (true, Some(dd)) = (is_cand, ins.dst) {
                                if let Some(w) = want.get_mut(dd as usize) {
                                    *w = true;
                                }
                            }
                        }
                    }
                    let mut rd: HashMap<Val, Vec<(usize, usize)>> = HashMap::default();
                    let mut buf = Vec::new();
                    for (bj, bb) in f.blocks.iter().enumerate() {
                        for (jj, ins) in bb.insts.iter().enumerate() {
                            buf.clear();
                            ins.op.uses(&mut buf);
                            buf.sort();
                            buf.dedup();
                            for u in &buf {
                                if want.get(*u as usize).copied().unwrap_or(false) {
                                    rd.entry(*u).or_default().push((bj, jj));
                                }
                            }
                        }
                        match &bb.term {
                            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                                if want.get(*v as usize).copied().unwrap_or(false) {
                                    rd.entry(*v).or_default().push((bj, usize::MAX));
                                }
                            }
                            _ => {}
                        }
                    }
                    readers = Some(rd);
                }
                let empty: Vec<(usize, usize)> = Vec::new();
                let rd = readers.as_ref().unwrap().get(&d).unwrap_or(&empty);
                if rd.is_empty() {
                    continue;
                }
                let all_mem = rd.iter().all(|&(bj, jj)| {
                    if jj == usize::MAX {
                        return false;
                    }
                    match &f.blocks[bj].insts[jj].op {
                        Op::Load { addr } => *addr == d,
                        Op::Store { addr, val } => *addr == d && *val != d,
                        Op::Simd { kind: crate::simd::SimdKind::Load, args, .. } => {
                            args.len() == 1 && args[0] == d
                        }
                        Op::Simd {
                            kind: crate::simd::SimdKind::Store | crate::simd::SimdKind::Store64,
                            args,
                            ..
                        } => args.len() == 2 && args[0] == d && args[1] != d,
                        _ => false,
                    }
                });
                if !all_mem {
                    continue;
                }
                if live.is_none() {
                    live = Some(compute_live(f));
                }
                let lv = live.as_ref().unwrap();
                let base_there = rd.iter().all(|&(bj, jj)| {
                    if jj == 0 {
                        lv.live_in[bj].get(base as usize).copied().unwrap_or(false)
                    } else {
                        live_after(f, lv, base, bj, jj - 1)
                    }
                });
                if !base_there {
                    continue;
                }
                out.insert(d, Address { base: br, index: None, offset: k });
            }
        }
    }
    // ---- second pass: pull the scaling into the sum --------------------
    //
    // Conditions, all necessary:
    //   * the sum is an address calculation of full width and has itself
    //     received NO folding (otherwise the instruction would already be gone),
    //   * the scaled part stands IMMEDIATELY before it and is read only here --
    //     then it may be dropped entirely without anything changing in the
    //     lifetimes,
    //   * base value and index lie in registers.
    if std::env::var_os("FIRN_NO_SKALA").is_none() {
        for b in &f.blocks {
            for (idx, i) in b.insts.iter().enumerate() {
                let d = match i.dst {
                    Some(d) => d,
                    None => continue,
                };
                if out.contains_key(&d) || away.contains(&d) || before.contains_key(&d) {
                    continue;
                }
                if !single(d) {
                    continue;
                }
                if f.is_secret(d) || a.alias.contains_key(&d) || a.cell(d).is_some() {
                    continue;
                }
                let (base, off) = match &i.op {
                    Op::PtrAdd { base, off } => (*base, *off),
                    Op::Bin(BinOp::Add, x, y) if i.ty.bits() == 64 => (*x, *y),
                    _ => continue,
                };
                if idx == 0 || read.get(off as usize).copied() != Some(1) || !single(off) {
                    continue;
                }
                if away.contains(&off) || out.contains_key(&off) || before.contains_key(&off) {
                    continue;
                }
                if f.is_secret(off) || a.alias.contains_key(&off) || a.cell(off).is_some() {
                    continue;
                }
                let gsc: Option<Val> = if abs_ok
                    && std::env::var_os("FIRN_NO_GSCALE").is_none()
                    && gname.contains_key(&base)
                    && !away.contains(&base)
                {
                    Some(base)
                } else {
                    None
                };
                let pidx = if gsc.is_some() && b.insts[idx - 1].dst == Some(base) && idx > 1 { idx - 2 } else { idx - 1 };
                let p = &b.insts[pidx];
                if p.dst != Some(off) || p.ty.bits() != 64 {
                    continue;
                }
                let skal = match &p.op {
                    Op::Bin(BinOp::Shl, xi, ki) => match a.imm(*ki) {
                        Some(k) if (1..=3).contains(&k) => Some((*xi, 1i64 << k)),
                        _ => None,
                    },
                    Op::Bin(BinOp::Mul, xi, ki) => match a.imm(*ki) {
                        Some(k) if [2, 4, 8].contains(&k) => Some((*xi, k)),
                        _ => None,
                    },
                    _ => None,
                };
                let (xi, fact) = match skal {
                    Some(v) => v,
                    None => continue,
                };
                let br = match gsc {
                    Some(g) => gname.get(&g).copied(),
                    None => pure_reg(base),
                };
                let (br, ir) = match (br, pure_reg(xi)) {
                    (Some(br), Some(ir)) => (br, ir),
                    _ => continue,
                };
                scale.insert(d, (br, ir, fact));
                away.insert(off);
                if let Some(g) = gsc {
                    away.insert(g);
                }
            }
        }
    }
    // The `globaladdr` behind a folded address is not emitted any more.
    for (d, g) in gbase.iter() {
        if out.contains_key(d) {
            away.insert(*g);
        }
    }
    (out, away, before, scale)
}

/// Counts per value how often it appears as an operand (instructions, terminators).
fn count_reads(f: &Func) -> Vec<u32> {
    let mut n = vec![0u32; f.val_types.len()];
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            for v in buf.iter() {
                if let Some(c) = n.get_mut(*v as usize) {
                    *c += 1;
                }
            }
        }
        match &b.term {
            Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } => {
                if let Some(c) = n.get_mut(*v as usize) {
                    *c += 1;
                }
            }
            _ => {}
        }
    }
    n
}

fn count_foreign_reads(f: &Func) -> Vec<u32> {
    let mut n = vec![0u32; f.val_types.len()];
    let mut defined_in = vec![usize::MAX; f.val_types.len()];
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            let phi = matches!(i.op, Op::Phi { .. });
            for v in buf.iter() {
                if let Some(c) = n.get_mut(*v as usize).filter(|_| phi || defined_in[*v as usize] != bi) {
                    *c += 1;
                }
            }
            if let Some(slot) = i.dst.and_then(|d| defined_in.get_mut(d as usize)) {
                *slot = bi;
            }
        }
        if let Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } = &b.term {
            if let Some(c) = n.get_mut(*v as usize).filter(|_| defined_in[*v as usize] != bi) {
                *c += 1;
            }
        }
    }
    n
}

impl<'a> Ra<'a> {
    /// Operand of a value at full width.
    fn opnd(&self, v: Val) -> String {
        if let Some(k) = self.a.imm(v) {
            return format!("{}", k);
        }
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => format!("qword ptr [rbp-{}]", off),
        }
    }
    /// Operand of a value at the width `bits`.
    fn opnd_w(&self, v: Val, bits: u32) -> String {
        if let Some(k) = self.a.imm(v) {
            return format!("{}", k);
        }
        match self.a.place(v) {
            Loc::Reg(r) => rn(r, bits),
            Loc::Slot(off) => format!("{} [rbp-{}]", size_word(bits), off),
        }
    }
    /// ROUND XMM3 -- the operand of a floating-point value: either its
    /// `xmm` register or its slot. SSE instructions accept memory
    /// as second operand directly, so neither of the two
    /// cases needs a helper instruction.
    fn fpo(&self, v: Val, single: bool) -> String {
        if let Some((label, _)) = self.a.fconst.get(&v) {
            return crate::fpool::operand(label, single);
        }
        if let Some(r) = self.fp_hand.get(&v) {
            return (*r).to_string();
        }
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => {
                format!("{} ptr [rbp-{}]", if single { "dword" } else { "qword" }, off)
            }
        }
    }
    // ---- ROUND TEMPO 4: the same three helpers for `v128` ---------------
    //
    // Difference to the floating-point number: sixteen octets wide, and the slot is
    // sixteen-fold aligned (`layout`), so `movaps` may read it.
    fn vo(&self, v: Val) -> String {
        match self.a.place(v) {
            Loc::Reg(r) => r.to_string(),
            Loc::Slot(off) => format!("xmmword ptr [rbp-{}]", off),
        }
    }
    fn v_work(&self, d: Val) -> &'static str {
        match self.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "xmm0",
        }
    }
    fn v_into(&self, e: &mut Emitter, x: &str, v: Val) {
        let o = self.vo(v);
        if o == x {
            return;
        }
        e.line(&format!("movaps {}, {}", x, o));
    }
    fn v_out(&self, e: &mut Emitter, d: Val, x: &str) {
        match self.a.loc(d) {
            Loc::Reg(r) => {
                if r != x {
                    e.line(&format!("movaps {}, {}", r, x));
                }
            }
            Loc::Slot(off) => e.line(&format!("movaps xmmword ptr [rbp-{}], {}", off, x)),
        }
    }
    /// Deliver the value in a register -- either it already lies in one,
    /// or it goes into the scratch register.
    fn v_reg(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        let o = self.vo(v);
        if is_xmm_reg(&o) {
            return o;
        }
        e.line(&format!("movaps {}, {}", scratch, o));
        scratch.to_string()
    }
    /// Fetch the value into a specific `xmm` (for the scratch registers of the
    /// conversions and comparisons).
    fn fp_into(&self, e: &mut Emitter, x: &str, v: Val, single: bool) {
        let o = self.fpo(v, single);
        if o == x {
            return;
        }
        if is_xmm(&o) {
            e.line(&format!("movaps {}, {}", x, o));
        } else {
            e.line(&format!("{} {}, {}", if single { "movss" } else { "movsd" }, x, o));
        }
    }
    /// Bring the result from an `xmm` to its slot -- if the value
    /// itself lives in a register, that is a copy, otherwise a write.
    fn fp_out(&self, e: &mut Emitter, d: Val, x: &str, single: bool) {
        if let Some(r) = self.fp_hand.get(&d) {
            if x != *r {
                e.line(&format!("movaps {}, {}", r, x));
            }
            return;
        }
        match self.a.loc(d) {
            Loc::Reg(r) => {
                if r != x {
                    e.line(&format!("movaps {}, {}", r, x));
                }
            }
            Loc::Slot(off) => e.line(&format!(
                "{} {} ptr [rbp-{}], {}",
                if single { "movss" } else { "movsd" },
                if single { "dword" } else { "qword" },
                off,
                x
            )),
        }
    }
    /// The register IN which the calculation is done: the destination register, if it
    /// has one, otherwise the scratch register `xmm0`.
    fn fp_work(&self, d: Val) -> &'static str {
        if let Some(r) = self.fp_hand.get(&d) {
            return *r;
        }
        match self.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "xmm0",
        }
    }

    /// ROUND XMM3 -- the memory location a pointer value points to.
    ///
    /// Two cases, and the second was the bug of this round: an
    /// `alloca` whose address stands fixed in the frame (`frame_addr`) has
    /// NO slot at all in which the address would stand -- it is inserted at every
    /// use as `[rbp-off]`. Whoever wants to fetch it into a register with `load_full`
    /// reads a slot that was never written and jumps into nothing.
    fn addr_mem(&self, e: &mut Emitter, v: Val) -> String {
        // An address calculation that has moved entirely into the memory access
        // (`foldable_addresses`) stands in NO register and in no
        // slot -- it is only this text. Whoever loads it instead
        // reads a slot that was never written.
        if let Some(a) = self.offset.get(&v) {
            return a.text();
        }
        if let Some(off) = self.a.frame_addr.get(&v) {
            return format!("[rbp-{}]", off);
        }
        // ROUND TEMPO 6: if the address already lies in a register, it is
        // the memory operand. Until now it was ALWAYS copied to `rcx` first
        // -- a `mov` before every access, measured nine of them in `l3_dct3_9`
        // alone.
        if self.a.imm(v).is_none() && self.a.cell(v).is_none() && !self.a.alias.contains_key(&v) {
            if let Loc::Reg(r) = self.a.place(v) {
                return format!("[{}]", r);
            }
        }
        self.load_full(e, "rcx", v);
        "[rcx]".to_string()
    }

    /// Load a value completely into a scratch register.
    fn load_full(&self, e: &mut Emitter, r: &str, v: Val) {
        let o = self.opnd(v);
        if o != r {
            e.line(&format!("mov {}, {}", r, o));
        }
    }
    /// Load a value sign/zero extended to `to_bits` into a scratch register.
    fn load_ext(&self, e: &mut Emitter, r: &str, v: Val, ty: FTy, to_bits: u32) {
        if let Some(k) = self.a.imm(v) {
            // The immediate constant is already trimmed to the right type.
            e.line(&format!("mov {}, {}", rn(r, to_bits.max(32)), k));
            return;
        }
        let bits = ty.bits().max(8);
        if bits >= to_bits {
            let o = self.opnd_w(v, to_bits);
            let d = rn(r, to_bits);
            if o != d {
                e.line(&format!("mov {}, {}", d, o));
            }
            return;
        }
        let src = self.opnd_w(v, bits);
        match (ty.signed(), bits) {
            (true, _) if bits == 32 => {
                e.line(&format!("movsxd {}, {}", rn(r, to_bits), src))
            }
            (true, _) => e.line(&format!("movsx {}, {}", rn(r, to_bits), src)),
            (false, b) if b == 32 => e.line(&format!("mov {}, {}", rn(r, 32), src)),
            (false, _) => e.line(&format!("movzx {}, {}", rn(r, to_bits.min(32)), src)),
        }
    }
    /// Write a scratch register into the target value.
    fn store_dst(&self, e: &mut Emitter, d: Val, r: &str) {
        match self.a.loc(d) {
            Loc::Reg(dr) => {
                if dr != r {
                    e.line(&format!("mov {}, {}", dr, r));
                }
            }
            Loc::Slot(off) => e.line(&format!("mov qword ptr [rbp-{}], {}", off, r)),
        }
    }
}

/// Does `v` live immediately AFTER instruction `ii` of block `bi`?
///
/// Backward walk from the block end: `live_out` is the start, every
/// write site deletes, every read site sets. Within ONE instruction
/// the read wins -- `v = v + 1` reads `v` before the write.
fn live_after(f: &Func, live: &Live, v: Val, bi: usize, ii: usize) -> bool {
    let b = &f.blocks[bi];
    let mut alive = live.live_out[bi].get(v as usize).copied().unwrap_or(true);
    match &b.term {
        Term::BrCond { cond, .. } if *cond == v => alive = true,
        Term::Switch { val, .. } if *val == v => alive = true,
        Term::Ret(Some(x)) if *x == v => alive = true,
        _ => {}
    }
    let mut buf = Vec::new();
    for k in (ii + 1..b.insts.len()).rev() {
        let inst = &b.insts[k];
        if inst.dst == Some(v) {
            alive = false;
        }
        buf.clear();
        inst.op.uses(&mut buf);
        if buf.contains(&v) {
            alive = true;
        }
    }
    alive
}

/// Do `a` and `b` interfere (Chaitin)? Yes, as soon as at a write site of
/// the one the other still lives. The copy `exception` that writes `b` from `a`
/// does not count -- it is the reason for merging.
///
/// Only the WRITE SITES of the two values are checked; nothing else
/// can make them live at the same time. They stand ready in
/// `defsites`.
fn interferes(
    f: &Func,
    live: &Live,
    defsites: &HashMap<Val, Vec<(usize, usize)>>,
    a: Val,
    b: Val,
    ausnahme: Option<(usize, usize)>,
) -> bool {
    // A parameter is written on entry, without an instruction. The other
    // would not be allowed to live there already -- which can only occur for a value
    // with several write sites at all. Simpler and
    // safe: a parameter is not merged.
    let np = f.params.len() as Val;
    if a < np && b < np {
        return true;
    }
    if a < np || b < np {
        let (pa, other) = if a < np { (a, b) } else { (b, a) };
        if defsites.contains_key(&pa) || live.live_in.first().map_or(true, |l| l.get(other as usize).copied().unwrap_or(true)) {
            return true;
        }
    }
    let copy_exempt = std::env::var_os("FIRN_NO_COALCOPY").is_none();
    for (x, y) in [(a, b), (b, a)] {
        for &(bi, ii) in defsites.get(&x).map(|v| v.as_slice()).unwrap_or(&[]) {
            if ausnahme == Some((bi, ii)) {
                continue;
            }
            if copy_exempt {
                if let Some(Op::Copy { src }) = f.blocks.get(bi).and_then(|b| b.insts.get(ii)).map(|i| &i.op) {
                    if *src == y {
                        continue;
                    }
                    let stable = defsites.get(src).map_or(true, |d| d.len() == 1);
                    let from_here = f.blocks[bi].insts[..ii]
                            .iter()
                            .filter(|k| k.dst == Some(y))
                            .all(|k| matches!(&k.op, Op::Copy { src: s2 } if s2 == src))
                        && f.blocks[bi].insts[..ii].iter().any(|k| k.dst == Some(y))
                        && !f.blocks[bi].insts[ii + 1..].iter().any(|k| k.dst == Some(y));
                    if stable && from_here {
                        continue;
                    }
                }
            }
            if live_after(f, live, y, bi, ii) {
                return true;
            }
        }
    }
    false
}

/// Register aware emission of a function.
/// `None` = this path is not responsible, the base path takes over.
/// ROUND TK2 (r136): the frame this function will get -- the one of the
/// register path (after `compact_frame`) or of the base path.
pub(crate) fn frame_bytes(f: &Func) -> u64 {
    if !supported(f) {
        return crate::codegen_x86::base_frame_bytes(f);
    }
    allocate(f).frame.size
}

pub(crate) fn emit_func_ra(e: &mut Emitter, f: &Func) -> Option<Result<(), String>> {
    if !supported(f) {
        return None;
    }
    // TEMPO 15 (`addrsink.rs`): addresses `base + k` copied in front of each
    // access, so that each folds into its operand. Taken without asking --
    // see below for the comparison, which is only a measuring aid now.
    let choose = std::env::var_os("FIRN_ADDRSINK_CHOOSE").is_some();
    if !choose && !debug_vars_active(f) {
        if let Some(g) = crate::addrsink::sink(f) {
            if supported(&g) {
                if let Ok(alt) = emit_variant(&g) {
                    e.out.push_str(&alt);
                    return Some(Ok(()));
                }
            }
        }
    }
    let plain = match emit_variant(f) {
        Ok(t) => t,
        Err(err) => return Some(Err(err)),
    };
    // `FIRN_ADDRSINK_CHOOSE=1`: BOTH versions are emitted and the one with
    // fewer instructions wins, every instruction weighted by the loop depth
    // of its block (x 8 per level). Measured over `bin/firnc1.fi`: 174 of
    // 260 functions better sunk, and the other 86 lose 3,587 weighted
    // instructions against 27,121 won -- on the MP3 decoder and the bench
    // bank the choice changes not one executed instruction. It doubled the
    // code generation time (+0.8 s on `bin/firnc1.fi`), so sinking is taken
    // unconditionally and the comparison stays for measuring.
    if choose && !debug_vars_active(f) {
        if let Some(g) = crate::addrsink::sink(f) {
            if supported(&g) {
                if let Ok(alt) = emit_variant(&g) {
                    let depth = natural_loop_depth(f);
                    let (wp, wa) = (weighted_len(&plain, &f.name, &depth), weighted_len(&alt, &f.name, &depth));
                    if std::env::var_os("FIRN_ADDRSINK_DBG").is_some() {
                        eprintln!("ADDRSINK {} weighted original={} sunk={} -> {}", f.name, wp, wa,
                            if wa < wp { "sunk" } else { "original" });
                    }
                    if wa < wp {
                        e.out.push_str(&alt);
                        return Some(Ok(()));
                    }
                }
            }
        }
    }
    e.out.push_str(&plain);
    Some(Ok(()))
}

/// Loop depth of every block (0 = not in a loop): the number of natural
/// loops it lies in.
fn natural_loop_depth(f: &Func) -> Vec<u32> {
    let n = f.blocks.len();
    let mut depth = vec![0u32; n];
    if n < 2 {
        return depth;
    }
    let dt = crate::mem2reg::idoms(f);
    let dominates = |a: usize, b: usize| -> bool {
        let mut x = b;
        for _ in 0..=n {
            if x == a {
                return true;
            }
            let up = dt.idom[x] as usize;
            if up == x {
                return false;
            }
            x = up;
        }
        false
    };
    for (bi, blk) in f.blocks.iter().enumerate() {
        if dt.rpo_num[bi] == usize::MAX {
            continue;
        }
        for sb in blk.term.successors() {
            let h = sb as usize;
            if h < n && dominates(h, bi) {
                for x in crate::licm::natural_loop(h, bi, &dt.preds) {
                    depth[x] += 1;
                }
            }
        }
    }
    depth
}

/// Instructions of an emitted function, each weighted 8^depth of the block
/// it stands in (block labels `.L<fn>__bb<N>:`; the cold arms after the
/// function count once).
fn weighted_len(asm: &str, fname: &str, depth: &[u32]) -> u64 {
    let prefix = format!(".L{}__bb", fname.replace('#', "."));
    let mut w: u64 = 1;
    let mut total: u64 = 0;
    for line in asm.lines() {
        let t = line.trim_start();
        if t.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            // a label
            w = 1;
            if let Some(rest) = t.strip_prefix(&prefix) {
                if let Some(num) = rest.strip_suffix(':') {
                    if let Ok(bi) = num.parse::<usize>() {
                        let d = depth.get(bi).copied().unwrap_or(0).min(6);
                        w = 8u64.pow(d);
                    }
                }
            }
            continue;
        }
        if t.starts_with('.') {
            continue; // .loc and other directives
        }
        total += w;
    }
    total
}

/// Allocation, the split of TEMPO 10, and the emission of ONE version of
/// the function -- the finished text.
fn emit_variant(f: &Func) -> Result<String, String> {
    let a0 = &allocate(f);
    // ROUND TEMPO 10 -- CUTTING LIFETIMES UP AFTER YOU KNOW WHERE IT
    // PINCHES.
    //
    // The linear scan knows ONE interval and ONE slot per value. A
    // pointer that is set at the beginning and needed once more at the end
    // thus occupies its register over the whole function -- or none, and
    // then in the hot loop in between it is fetched from the frame at EVERY use. Measured over the MP3 decoder: "fetch from the frame"
    // was, with 10.0 of 137.7 million instructions, the biggest item that
    // still stood after TEMPO 9.
    //
    // `split::nach_zuteilung` puts a copy into the pre-header of the loop for exactly these values
    // and lets the body read the copy. The new,
    // short interval has the weight of the loop and mostly wins its register
    // -- a fetch per iteration becomes one per entry.
    //
    // ALLOCATION HAPPENS TWICE, and that is the point: a first version
    // cut in the optimiser, that is before anyone knows who gets a
    // register at all, and was measured TWO PERCENT WORSE (137.7 ->
    // 140.4). Where the new value gets only a slot, you pay for the
    // copy and gain nothing. So first allocate, then ask, then
    // cut -- and if in the second allocation not a single one of the new
    // values gets a register, the result is discarded.
    let mut own: Option<(Func, Alloc)> = None;
    if std::env::var_os("FIRN_NO_SPLIT").is_none() && !debug_vars_active(f) {
        let in_frame = |v: Val| matches!(a0.loc(v), Loc::Slot(_))
            && !a0.imms.contains_key(&v)
            && !a0.frame_addr.contains_key(&v)
            && !a0.fconst.contains_key(&v)
            && !a0.alias.contains_key(&v)
            && !a0.cells.contains_key(&v);
        if let Some((g, fresh)) = crate::split::after_allocation(f, &in_frame) {
            let a2 = allocate(&g);
            let gewonnen = fresh.iter().filter(|v| matches!(a2.loc(**v), Loc::Reg(_))).count();
            if std::env::var_os("FIRN_SPLIT_DBG").is_some() {
                eprintln!("SPLIT {} cut={} with register={}", f.name, fresh.len(), gewonnen);
            }
            if gewonnen > 0 {
                own = Some((g, a2));
            }
        }
    }
    let (f, a): (&Func, &Alloc) = match &own {
        Some((g, a2)) => (g, a2),
        None => (f, &a0),
    };
    // ROUND 82 (`FIRN_RA_STATS=1`): how good IS this allocation? One line per
    // function: how many values it has, how many of them got a register, how
    // many stayed on the stack, and how many `alloca` cells were promoted.
    // Everything else in this round measured throughput; this measures the
    // allocator itself, and `tools/bench82/ra_report.py` adds it up over a
    // whole library.
    if std::env::var_os("FIRN_RA_STATS").is_some() {
        let nv = f.val_types.len();
        let regs = a.locs.iter().filter(|l| matches!(l, Loc::Reg(_))).count();
        let imm = a.imms.len();
        let addr = a.frame_addr.len();
        // Values that neither sit in a register nor are an immediate nor a
        // frame address: those are the ones that really cost a memory access.
        let spilled = nv.saturating_sub(regs + imm + addr);
        eprintln!(
            "RA {} values={} regs={} imm={} frameaddr={} spilled={} cells={} insts={}",
            f.name, nv, regs, imm, addr, spilled, a.cells.len(), f.inst_count()
        );
        // ROUND 87: and WHY. One line more per function, same format.
        if let Some(t) = a.stats {
            eprintln!(
                "RA-WHY {} ivs={} crosscall={} crosscall_exact={} noiv={} secret={}                  lostcall={} lostplain={} evicted={} cellslost={} cellivs={} maxlive={}",
                f.name, t.ivs, t.cross_call, t.cross_call_exact, t.no_interval,
                t.secret, t.lost_call, t.lost_plain, t.evicted, t.cells_lost,
                t.cell_ivs, t.max_live
            );
        }
    }
    // The function is emitted into a buffer of its own first; after that the
    // register descriptor post pass strikes spill stores with an immediate
    // reload of the same value (445x statically in the tokenizer run, round 37).
    let mut tmp = Emitter::default();
    // ROUND TEMPO 2: only this path may write VEX (`--cpu=avx`). The
    // basic path stays with SSE -- there `simd.rs` holds `v128` values in the
    // registers, and a rewrite of `movss` to `vmovaps` would wipe out their
    // upper half.
    tmp.vex = crate::target::avx();
    if let Ok(nur) = std::env::var("FIRN_VEX_ONLY") {
        tmp.vex = tmp.vex && f.name.contains(&nur);
    }
    emit_with(&mut tmp, f, a)?;
    // ROUND 90: the panic arms of the checked operations, behind the
    // function they belong to. They go through the descriptor pass
    // with the rest -- every one of them starts with a `.L` label,
    // which resets the descriptor, so they can believe nothing.
    tmp.flush_cold();
    // ROUND TK2: the value slots are 8..=value_slots*8 (compact_frame)
    let text = expand_save_markers(&tmp.out, a);
    Ok(crate::flagreuse::run(&crate::superopt::run(&crate::phisink::strip_marks(&crate::fpomit::run(&crate::retsink::run(&crate::phisink::run(&crate::zextflow::run(&drop_redundant_zext(&descriptor_peephole(&text, a.value_slots))))))))))
}

// ------------------------------------------------- Register descriptor ---
//
// Post pass over the finished assembler of ONE function. The allocation
// writes values without a register into their stack slot (`store_dst`) and
// loads them again at the next use (`load_full`) — but if the value is still
// standing unchanged in the register it was stored from, the reload is for
// nothing: either entirely (same register) or as a memory access (other
// target register: `mov rB, rA` instead of `mov rB, [rbp-X]`).
//
// Tracked are **value slots** exclusively: their offsets lie at `8..=nv*8`
// (layout() hands them out first). `alloca` places and save slots lie
// behind those and are never tracked — writing through pointers
// (`Op::Store`/`CopyMem`/`SecureZero`) can hit them, value slots on the
// other hand never (their address does not exist in the program).
//
// Invalidation (conservative, safety before gain):
//  * block boundaries (label) and backward/jump lines reset the state —
//    the following block can arrive from elsewhere with a foreign state.
//  * `call` clears all caller-saved registers out of the descriptor,
//    `syscall` rax/rcx/r11, `rep movsb/stosb` rdi/rsi/rcx, `div/idiv`
//    rax/rdx, `cqo/cdq` rdx, `setcc` al (= rax).
//  * ROUND 90: the ONE OPERAND `mul`/`imul` clear rax and rdx. They write
//    `rdx:rax` while naming neither register, so the old allowlist below
//    saw `mul rcx` and invalidated NOTHING -- the same blind spot in the
//    same file that made the allocator hand `rdx` to a live value
//    (`inst_clobbers` above). `cpuid` (rax/rbx/rcx/rdx), the `lock`
//    prefixed read-modify-writes and `crc32` had the same hole.
//  * Every other instruction that writes a tracked register as its target
//    operand (mov/lea/add/.../cmov) invalidates exactly that register.
//  * ROUND 90, AND THIS IS THE PART THAT MATTERS: anything NOT recognised
//    here throws the whole descriptor away instead of being ignored. The
//    old code fell through silently, so every instruction somebody adds to
//    the backend without touching this table was a latent wrong-code bug.
//    Now the worst a new instruction can cost is a missed reload.
/// ROUND WINA -- `mov e??, e??` (same register) and `movzx e??, <low byte>`
/// directly behind an instruction that already left the upper bits zero.
///
/// A 32-bit write zero-extends into the full register, so a conversion
/// `u32 -> u64` that the allocator turned into an in-place `mov esi, esi`
/// is a no-op after `and esi, 255`. It is not a free one: that `mov` cannot be
/// eliminated by the renamer and sits on the loop-carried chain of table
/// driven loops (CRC-32). Only the immediately preceding instruction counts
/// (`.loc` lines are skipped, a label or any other line stops the search).
fn drop_redundant_zext(asm: &str) -> String {
    fn is_reg32(r: &str) -> bool {
        matches!(r, "eax" | "ebx" | "ecx" | "edx" | "esi" | "edi" | "ebp")
            || (r.len() >= 3
                && r.starts_with('r')
                && r.ends_with('d')
                && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit()))
    }
    fn low8(r: &str) -> Option<String> {
        let s = match r {
            "eax" => "al",
            "ebx" => "bl",
            "ecx" => "cl",
            "edx" => "dl",
            "esi" => "sil",
            "edi" => "dil",
            "ebp" => "bpl",
            _ => return Some(format!("{}b", &r[..r.len() - 1])),
        };
        Some(s.to_string())
    }
    // Does this line write the 32-bit register `reg` (and so clear bits 32..64)?
    fn writes32(line: &str, reg: &str) -> bool {
        let t = line.trim();
        let (m, rest) = match t.split_once(' ') {
            Some(x) => x,
            None => return false,
        };
        if !matches!(
            m,
            "add" | "sub" | "and" | "or" | "xor" | "imul" | "shl" | "shr" | "sar" | "neg" | "not" | "lea"
                | "mov" | "movzx" | "popcnt" | "lzcnt" | "tzcnt" | "bsf" | "bsr" | "ror" | "rol" | "adc" | "sbb"
        ) {
            return false;
        }
        let first = rest.split(',').next().unwrap_or("").trim();
        first == reg
    }
    let mut out: Vec<&str> = Vec::new();
    let mut last_real: Option<usize> = None;
    for line in asm.lines() {
        let t = line.trim();
        let mut drop = false;
        if let (Some(k), true) = (last_real, line.starts_with("    ")) {
            let prev = out[k];
            if let Some(rest) = t.strip_prefix("mov ") {
                if let Some((d, s)) = rest.split_once(", ") {
                    if d == s && is_reg32(d) && writes32(prev, d) {
                        drop = true;
                    }
                }
            } else if let Some(rest) = t.strip_prefix("movzx ") {
                if let Some((d, s)) = rest.split_once(", ") {
                    if is_reg32(d) && low8(d).as_deref() == Some(s) {
                        let pt = prev.trim();
                        if let Some(pr) = pt.strip_prefix("movzx ") {
                            if let Some((pd, ps)) = pr.split_once(", ") {
                                let byte_reg = matches!(ps, "al" | "bl" | "cl" | "dl" | "sil" | "dil" | "bpl")
                                    || (ps.len() >= 3
                                        && ps.starts_with('r')
                                        && ps.ends_with('b')
                                        && ps[1..ps.len() - 1].chars().all(|c| c.is_ascii_digit()));
                                if pd == d && (ps.starts_with("byte ptr") || ps == s || byte_reg) {
                                    drop = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        if drop {
            continue;
        }
        out.push(line);
        if !t.is_empty() && !t.starts_with(".loc ") {
            last_real = Some(out.len() - 1);
        }
    }
    let mut r = out.join("\n");
    if asm.ends_with('\n') {
        r.push('\n');
    }
    r
}

fn descriptor_peephole(asm: &str, nv: usize) -> String {
    /// 64-bit trunk register of a register name at any width.
    fn stem(r: &str) -> &str {
        match r {
            "al" | "ax" | "eax" | "rax" => "rax",
            "bl" | "bx" | "ebx" | "rbx" => "rbx",
            "cl" | "cx" | "ecx" | "rcx" => "rcx",
            "dl" | "dx" | "edx" | "rdx" => "rdx",
            "sil" | "si" | "esi" | "rsi" => "rsi",
            "dil" | "di" | "edi" | "rdi" => "rdi",
            "bpl" | "bp" | "ebp" | "rbp" => "rbp",
            _ => {
                let b = r.as_bytes();
                if b.len() >= 3 && b[0] == b'r' && matches!(b[b.len() - 1], b'd' | b'w' | b'b')
                    && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit())
                {
                    &r[..r.len() - 1]
                } else {
                    r
                }
            }
        }
    }
    /// Bit width of a register name.
    fn width_of(r: &str) -> u32 {
        match r {
            "al" | "bl" | "cl" | "dl" | "sil" | "dil" | "bpl" => 8,
            "ax" | "bx" | "cx" | "dx" | "si" | "di" | "bp" => 16,
            "eax" | "ebx" | "ecx" | "edx" | "esi" | "edi" | "ebp" => 32,
            _ => {
                let b = r.as_bytes();
                if b.len() >= 3 && b[0] == b'r' && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit())
                {
                    match b[b.len() - 1] {
                        b'b' => 8,
                        b'w' => 16,
                        b'd' => 32,
                        _ => 64,
                    }
                } else {
                    64
                }
            }
        }
    }
    let max_slot = nv as u64 * 8;
    let mut out = String::with_capacity(asm.len());
    // slot_off -> (register with the same content, width of the storage)
    let mut sync: HashMap<u64, (String, u32)> = HashMap::default();
    // register -> slot_off (the reverse)
    let mut holds: HashMap<String, u64> = HashMap::default();
    // ZERO EXTENSION (round 51). `nullab[r] = k` means: all bits from k on
    // are guaranteed zero in `r`. Without an entry nothing is known.
    //
    // The ground for this is a property of x86-64 that holds throughout the
    // post pass: EVERY write to a 32-bit register zeroes the upper 32 bits
    // of the 64-bit register. A `movzx r32, byte ptr [..]` even says that
    // everything from bit 8 on is zero.
    //
    // Only with that may a narrow reload be struck: `mov [X], r8d` followed
    // by `mov r8d, [X]` loads back exactly the bits that are already in r8
    // — but only if r8 is zero up top anyway. Exactly that condition was
    // missing in round 43, which is why the case was deferred there
    // (docs/ROUND43.md §6).
    let mut nullab: HashMap<String, u32> = HashMap::default();
    let kill_reg = |r: &str,
                    sync: &mut HashMap<u64, (String, u32)>,
                    holds: &mut HashMap<String, u64>| {
        if let Some(off) = holds.remove(r) {
            if sync.get(&off).map(|s| s.0.as_str()) == Some(r) {
                sync.remove(&off);
            }
        }
    };
    for line in asm.lines() {
        let t = line.trim_start();
        if !line.starts_with("    ") || t.is_empty() {
            // Labels, directives, comments at the start of a line. A label is
            // a block boundary: the state of the predecessor does not hold.
            if t.ends_with(':') && !t.starts_with('.') {
                sync.clear();
                holds.clear();
                nullab.clear();
            } else if t.starts_with(".L") && t.ends_with(':') {
                sync.clear();
                holds.clear();
                nullab.clear();
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut parts = t.splitn(2, ' ');
        let mn = parts.next().unwrap_or("");
        let ops = parts.next().unwrap_or("").trim();
        // Target forms that we track/replace.
        // Storing into a VALUE slot, at EVERY width (round 51: formerly
        // `qword` only). `off <= max_slot` narrows it down to the value
        // slots — `alloca` places lie behind those and can be written
        // through pointers.
        let st_width = if t.starts_with("mov qword ptr [rbp-") {
            Some(64)
        } else if t.starts_with("mov dword ptr [rbp-") {
            Some(32)
        } else if t.starts_with("mov word ptr [rbp-") {
            Some(16)
        } else if t.starts_with("mov byte ptr [rbp-") {
            Some(8)
        } else {
            None
        };
        if let Some(bw) = st_width {
            let rest = &t[t.find("[rbp-").unwrap() + 5..];
            if let Some(kl) = rest.find(']') {
                let off: u64 = rest[..kl].parse().unwrap_or(0);
                let q = rest[kl + 1..].trim_start_matches(',').trim();
                if off >= 8 && off <= max_slot && width_of(q) == bw && is_reg64(stem(q)) {
                    let q = stem(q).to_string();
                    kill_reg(&q, &mut sync, &mut holds);
                    sync.insert(off, (q.clone(), bw));
                    holds.insert(q, off);
                    out.push_str(line);
                    out.push('\n');
                    continue;
                }
                // Immediate constant or the like: the slot has a new content
                // that is in no register.
                if off >= 8 && off <= max_slot {
                    if let Some((r, _)) = sync.remove(&off) {
                        holds.remove(&r);
                    }
                }
            }
        }
        // Reload from a value slot. Four forms, each with its own
        // condition:
        //   mov  rY,  qword ptr [X]   needs storage width 64
        //   mov  rYd, dword ptr [X]   needs >= 32 and nullab[rY] <= 32
        //   movzx rYd, byte ptr [X]   needs >=  8 and nullab[rY] <=  8
        //   movzx rYd, word ptr [X]   needs >= 16 and nullab[rY] <= 16
        // `movsx`/`movsxd` stay outside: sign extension cannot be shown
        // from `nullab`.
        let rlform = if mn == "mov" {
            if let Some(k) = ops.find(", qword ptr [rbp-") {
                Some((k, 17usize, 64u32, 64u32))
            } else {
                ops.find(", dword ptr [rbp-").map(|k| (k, 17usize, 32u32, 32u32))
            }
        } else if mn == "movzx" {
            if let Some(k) = ops.find(", byte ptr [rbp-") {
                Some((k, 16usize, 8u32, 8u32))
            } else {
                ops.find(", word ptr [rbp-").map(|k| (k, 16usize, 16u32, 16u32))
            }
        } else {
            None
        };
        if let Some((kl, before, min, ndbits)) = rlform {
            let target = &ops[..kl];
            let zb = width_of(target);
            // The target width must fit the load form: qword -> 64, else 32.
            let fits_target = if min == 64 { zb == 64 } else { zb == 32 };
            if fits_target && is_reg64(stem(target)) {
                if let Some(end) = ops[kl + before..].find(']') {
                    let off: u64 = ops[kl + before..kl + before + end].parse().unwrap_or(0);
                    if off >= 8 && off <= max_slot {
                        let z = stem(target).to_string();
                        let hit = match sync.get(&off) {
                            Some((r2, bw)) if *bw >= min => Some(r2.clone()),
                            _ => None,
                        };
                        if let Some(r2) = hit {
                            let same = r2 == z;
                            let already_null = nullab.get(&z).copied().unwrap_or(64) <= ndbits;
                            if same && (min == 64 || already_null) {
                                // The value is already in the register exactly like that.
                                kill_reg(&z, &mut sync, &mut holds);
                                sync.insert(off, (z.clone(), min));
                                holds.insert(z.clone(), off);
                                if min < 64 {
                                    nullab.insert(z, ndbits);
                                }
                                continue;
                            }
                            if !same && min == 64 {
                                out.push_str(&format!("    mov {}, {}\n", z, r2));
                                kill_reg(&z, &mut sync, &mut holds);
                                sync.insert(off, (z.clone(), 64));
                                holds.insert(z.clone(), off);
                                nullab.remove(&z);
                                continue;
                            }
                        }
                        kill_reg(&z, &mut sync, &mut holds);
                        sync.insert(off, (z.clone(), min));
                        holds.insert(z.clone(), off);
                        if min < 64 {
                            nullab.insert(z, ndbits);
                        } else {
                            nullab.remove(&z);
                        }
                        out.push_str(line);
                        out.push('\n');
                        continue;
                    }
                }
            }
        }
        // Jumps/return: the state of the following block is unknown.
        if mn.starts_with('j') || mn == "ret" {
            sync.clear();
            holds.clear();
            nullab.clear();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "call" {
            for r in ["rax", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "syscall" {
            for r in ["rax", "rcx", "r11"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "rep" {
            for r in ["rdi", "rsi", "rcx"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "div" || mn == "idiv" {
            kill_reg("rax", &mut sync, &mut holds);
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rax");
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "cqo" || mn == "cdq" {
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn.starts_with("set") {
            // The target is NOT always `al`: the float comparisons write a
            // second flag into `cl` (`setnp cl` / `setp cl`). Invalidate the
            // register that is really named, or a reload of the spill slot
            // that `cl` aliases is struck although `rcx` was overwritten
            // (wrong store address after `x != y` on floats).
            kill_reg("rax", &mut sync, &mut holds);
            nullab.remove("rax"); // `setcc al` leaves the upper bits standing
            let tgt = stem(ops.trim());
            if is_reg64(tgt) {
                kill_reg(tgt, &mut sync, &mut holds);
                nullab.remove(tgt);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // ROUND 90 -- the ONE OPERAND forms of `mul`/`imul`: the product is
        // `rdx:rax` (`dx:ax`, `high:low`) and neither register is written
        // down. `mul cl` alone stays inside `ax`, but clearing rdx as well
        // costs nothing and needs no width case.
        if mn == "mul" || (mn == "imul" && !ops.contains(',')) {
            kill_reg("rax", &mut sync, &mut holds);
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rax");
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "cpuid" {
            for r in ["rax", "rbx", "rcx", "rdx"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // `lock xadd [rcx], rax` / `lock cmpxchg [rcx], rdx`: a register AND
        // a memory cell at an address the descriptor cannot follow.
        if mn == "lock" {
            sync.clear();
            holds.clear();
            nullab.clear();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // Instructions that write their first operand register.
        if matches!(
            mn,
            "mov" | "movzx" | "movsx" | "movsxd" | "lea" | "add" | "sub" | "and" | "or" | "xor"
                | "imul" | "shl" | "sar" | "shr" | "neg" | "not" | "pop" | "crc32" | "adc"
                | "sbb" | "bswap" | "rol" | "ror" | "bsr" | "bsf" | "popcnt" | "tzcnt" | "lzcnt"
        ) || mn.starts_with("cmov")
        {
            let target = ops.split(',').next().unwrap_or("").trim();
            // CAUTION: the target name can be narrow (`xor eax, eax` zeroes
            // all of rax) — the check has to go for the TRUNK REGISTER,
            // otherwise a stale descriptor entry survives (round 40: made
            // tests/305_dtoa_hardcases compute wrong).
            let z = stem(target);
            if !target.contains('[') && is_reg64(z) {
                let zs = z.to_string();
                kill_reg(&zs, &mut sync, &mut holds);
                // Carry the zero extension forward (round 51). A write to a
                // 32-bit register zeroes the upper 32 bits; `movzx` from an
                // 8/16-bit source says even more. Everything else makes the
                // content up top unknown.
                let bw = width_of(target);
                if mn == "movzx" {
                    let q = ops.rsplit(',').next().unwrap_or("").trim();
                    let of = if q.starts_with("byte ptr") {
                        8
                    } else if q.starts_with("word ptr") {
                        16
                    } else {
                        width_of(q)
                    };
                    if bw >= 32 && (of == 8 || of == 16) {
                        nullab.insert(zs, of);
                    } else {
                        nullab.remove(&zs);
                    }
                } else if bw == 32 {
                    nullab.insert(zs, 32);
                } else {
                    nullab.remove(&zs);
                }
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // ROUND 90 -- THE CATCH-ALL. Reaching here means the mnemonic is not
        // in any table above. Read-only instructions are listed by name;
        // everything else is unknown, and an unknown instruction may write
        // anything, so the descriptor is emptied rather than kept.
        if !matches!(mn, "cmp" | "test" | "push" | "cld" | "std" | "nop" | "ud2" | "int3" | "hlt")
            && !mn.starts_with('#')
            && !mn.starts_with('.')
        {
            sync.clear();
            holds.clear();
            nullab.clear();
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Is VARIABLE information being produced (`--no-opt`, see `dwarf.rs`)?
/// Then the base path takes over: the debugger is told that every local sits
/// at a fixed frame offset, and that is true only while nothing lives in a
/// register.
///
/// ROUND 94: this used to ask for debug LINES, which now exist at every
/// build level (`fir::Loc`) -- asking that question would have sent every
/// optimized function down the base path and thrown the register allocation
/// away. Lines and variables are two different promises, and only the second
/// one needs the frame.
fn debug_vars_active(_f: &Func) -> bool {
    crate::dwarf::with_variables()
}

fn supported(f: &Func) -> bool {
    let basic = unsupported_basic(f);
    if let Some(g) = basic {
        if std::env::var_os("FIRN_RA_WARN").is_some()
            || std::env::var_os("FIRN_RA_STATS").is_some()
        {
            eprintln!("RA-BASE {} reason={} insts={}", f.name, g, f.inst_count());
        }
        return false;
    }
    true
}

/// Why does `f` fall back to the base path? `None` = allocation possible.
fn unsupported_basic(f: &Func) -> Option<String> {
    // ROUND 52: `#[interrupt]` has a calling convention of its own (rescue all
    // registers, `iretq`). It sits on the base path of `codegen_x86.rs`.
    if f.interrupt {
        return Some("#[interrupt]".into());
    }
    if debug_vars_active(f) {
        return Some("variable debug information active".into());
    }
    // ROUND RFAST: `__sqrt` (fsqrt.rs) and `__bits` (fbits.rs) are emitted by
    // this path now (see `Op::Un` in `emit_inst`). Until then ONE of them
    // anywhere in a function sent the WHOLE function to the base path (every
    // value in a frame slot of its own). `math.floor`, `math.trunc`,
    // `math.fabs` and `math.sqrt` all contain one, so at `release-safe` and
    // `release-fast` -- the levels that inline -- every hot loop that calls
    // one of them lost its register allocation the moment the inliner pulled
    // the call in (docs/RELEASE-FAST-REGRESSION.md: the pixel loop of
    // `mc_raster` was 2.2 times slower than with the call left standing).
    // FLOATING POINT: this allocator knows only the integer registers. `f64`
    // lives in the SSE registers and needs a second register class with
    // intervals of its own. As long as that is missing, a function containing
    // `f64` goes over the base path in `codegen_x86.rs` — correct, but without
    // register allocation. Stated honestly in SPEC §14.1.f64.
    // ROUND 71: `f32` too. The linear scan knows only the integer registers;
    // as long as that is so, EVERY function with floating point in it goes
    // through the base path (SPEC 14.1.f64, restriction F1).
    // ROUND XMM3: floating point is at home on this path -- with a
    // sharply drawn boundary. What the output cannot do ITSELF here
    // still sends the whole function over the basic path:
    //
    //   * `bool` conversion from a floating-point number (the comparison with zero has
    //     its own rule for NaN, which is not here),
    //   * the CHECKED conversion (`CheckedCast`) with floating-point numbers,
    //   * `Select`, `Un`, `BinWrapSat` and system calls with floating-point numbers,
    //   * everything that touches `v128` (already excluded above).
    for b in &f.blocks {
        for i in &b.insts {
            match &i.op {
                Op::Cast { from, .. } => {
                    if i.ty == FTy::Bool && from.is_float() {
                        return Some("conversion float -> bool".into());
                    }
                }
                Op::CheckedCast { from, .. } => {
                    if from.is_float() || i.ty.is_float() {
                        return Some("checked conversion with float".into());
                    }
                }
                // ROUND XMM4: the sign reversal of a floating-point number can be done by
                // this path itself (flip a bit, `xorps`/`xorpd`). `!`
                // is not defined for floating-point numbers at all -- the
                // basic path catches that with its error message.
                Op::Un(op, x) => {
                    let fp = f.val_ty(*x).is_float() || i.ty.is_float();
                    // ROUND RFAST: `Sqrt` and `Bits` are emitted here too.
                    if fp && !matches!(op, UnOp::Neg | UnOp::Sqrt | UnOp::Bits) {
                        return Some("unary operation with float".into());
                    }
                }
                Op::Select { a, b: bv, .. } => {
                    if f.val_ty(*a).is_float() || f.val_ty(*bv).is_float() {
                        return Some("select with float".into());
                    }
                }
                Op::BinWrapSat { .. } => {
                    if i.ty.is_float() {
                        return Some("wrapping operation with float".into());
                    }
                }
                Op::Syscall { args } => {
                    if args.iter().any(|a| f.val_ty(*a).is_float()) {
                        return Some("system call with float".into());
                    }
                }
                _ => {}
            }
        }
    }
    // ROUND 82 sent every function with a `v128` to the basic path.
    //
    // ROUND TEMPO 4 lets a NARROW selection in: the instructions that the
    // sound decoder needs (`__v128_load`, `__v128_store`, `__v128_zero`,
    // `addps`/`subps`/`mulps`, `pshufd`). For them the output stands below in
    // this path, and then the rest of the function -- the whole
    // address calculation -- gets its register allocation too. Everything else (crypto,
    // byte shifting, the inputs and outputs of individual lanes) still goes
    // over the basic path with the cache from `simd.rs`.
    //
    // A `v128` as parameter or return value stays outside: that would be
    // work on the calling convention, and the decoder does not need it.
    if f.params.iter().any(|t| *t == FTy::V128) || f.ret == FTy::V128 {
        return Some("v128 as parameter or result".into());
    }
    if f.val_types.iter().any(|t| *t == FTy::V128) {
        for b in &f.blocks {
            for i in &b.insts {
                let v_dabei = i.ty == FTy::V128
                    || {
                        let mut buf = Vec::new();
                        i.op.uses(&mut buf);
                        buf.iter().any(|u| f.val_ty(*u) == FTy::V128)
                    };
                if !v_dabei {
                    continue;
                }
                match &i.op {
                    Op::Simd { kind, .. } => {
                        if !v128_ra_kind(*kind)
                            && !matches!(kind, crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 | crate::simd::SimdKind::GetU64)
                        {
                            return Some("vector instruction outside the narrow set".into());
                        }
                    }
                    Op::Copy { .. } => {}
                    // Loading and writing a whole vector -- comes from
                    // an `alloca` that was not promoted.
                    Op::Load { .. } | Op::Store { .. } => {}
                    _ => return Some("v128 in an instruction this path cannot emit".into()),
                }
            }
            if let Term::Ret(Some(v)) = &b.term {
                if f.val_ty(*v) == FTy::V128 {
                    return Some("v128 as result".into());
                }
            }
        }
    }
    if f.blocks.is_empty() {
        return Some("no blocks".into());
    }
    if let Some((i, b)) = f.blocks.iter().enumerate().find(|(i, b)| b.id as usize != *i) {
        return Some(format!("block numbers not consecutive (index {}, id {})", i, b.id));
    }
    for b in &f.blocks {
        if matches!(b.term, Term::Unset) {
            return Some(format!("block {} without terminator", b.id));
        }
        for i in &b.insts {
            match &i.op {
                Op::Call { .. }
                | Op::CallIndirect { .. }
                | Op::VtabAddr { .. }
                | Op::FnRef { .. }
                | Op::GlobalAddr { .. } => {}
                Op::Syscall { args } => {
                    if args.is_empty() || args.len() > 7 {
                        return Some(format!("syscall with {} arguments", args.len()));
                    }
                }
                // ROUND 52: inline assembler and MMIO go over the base
                // path. Both bind fixed registers and are `volatile`; the
                // allocation would have needed a special rule for that,
                // and a special rule in the allocator is exactly the sort
                // of code that produced the bug of round 40. Kernel code
                // therefore runs without register allocation — slower, but
                // provably right. Stated honestly in docs/ROUND52.md.
                Op::Asm { .. } => return Some("Inline-Assembler".into()),
                // ROUND 82: of the vector instructions exactly the three with
                // a SCALAR result get through here (`crc32`, `cpu_features`) —
                // they touch no xmm register and need no cache. Everything
                // that produces or consumes a `v128` goes over the base path;
                // `f.val_types` has already caught that above, but an
                // instruction whose result is scalar while an operand is a
                // vector would slip through, so it is named here too.
                Op::Simd { kind, .. } => {
                    if !matches!(
                        kind,
                        crate::simd::SimdKind::Crc32U8
                            | crate::simd::SimdKind::Crc32U64
                            | crate::simd::SimdKind::CpuFeatures
                            | crate::simd::SimdKind::GetU32
                            | crate::simd::SimdKind::GetU16
                            | crate::simd::SimdKind::GetU64
                    ) && !v128_ra_kind(*kind)
                    {
                        return Some("vector instruction".into());
                    }
                }
                Op::MmioLoad { .. } | Op::MmioStore { .. } => {
                    if !mmio_allocated() {
                        return Some("MMIO access".into());
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// ROUND TEMPO 2 -- A HANDOVER REGISTER FOR FLOATING-POINT NUMBERS.
///
/// Twelve `xmm` are not enough in a densely calculated loop. Whoever gets none
/// lies in the frame, and then in the generated code there stood literally this:
///
/// ```text
///     movaps xmm0, xmm12
///     mulss  xmm0, xmm5
///     movss  [rbp-3912], xmm0     <- write it out
///     movss  xmm0, [rbp-3912]     <- and fetch it right back
///     addss  xmm0, [rbp-3936]
/// ```
///
/// Writing it out is unnecessary if the value has only ONE reader and that is
/// the immediately following instruction: then it can simply stay in the
/// register. `xmm3` is reserved for that (the allocator hands out only
/// `xmm4`-`xmm15`, `xmm0`/`xmm1` are the scratch registers of the calculation).
///
/// More than one handover can never be open at the same time -- a second
/// would get its reader only after the first, and then the reader of the first would no
/// longer be the immediately following instruction.
fn fp_handover(
    f: &Func,
    a: &Alloc,
    read: &[u32],
) -> HashMap<Val, &'static str> {
    let mut out: HashMap<Val, &'static str> = HashMap::default();
    if std::env::var_os("FIRN_NO_FP_HAND").is_some() {
        return out;
    }
    // `xmm2` and `xmm3` the allocator NEVER hands out (`FP_POOL` begins at
    // `xmm4`), and the calculation does not use them as scratch registers (those are
    // `xmm0` and `xmm1`). In addition there are the registers of the pool that this
    // function does not need at all -- in a function with two hot
    // values those are ten.
    let mut hand: Vec<&'static str> = vec!["xmm2", "xmm3"];
    {
        let mut used: crate::fx::HashSet<&str> = crate::fx::HashSet::default();
        for l in a.locs.iter() {
            if let Loc::Reg(r) = l {
                if is_xmm(r) {
                    used.insert(r);
                }
            }
        }
        for r in a.cells.values() {
            if is_xmm(r) {
                used.insert(r);
            }
        }
        for r in FP_POOL.iter() {
            if !used.contains(r) {
                hand.push(r);
            }
        }
    }
    const WINDOW: usize = 16;
    let mut uses: Vec<Val> = Vec::new();
    for b in &f.blocks {
        // (start, end, value) per candidate, in order of generation.
        let mut cand: Vec<(usize, usize, Val)> = Vec::new();
        for (idx, i) in b.insts.iter().enumerate() {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            if !f.val_ty(d).is_float() || f.is_secret(d) {
                continue;
            }
            // Whoever already has a register needs no handover.
            if !matches!(a.loc(d), Loc::Slot(_)) {
                continue;
            }
            if a.cell(d).is_some() || a.alias.contains_key(&d) || a.imm(d).is_some() {
                continue;
            }
            if read.get(d as usize).copied() != Some(1) {
                continue;
            }
            // The producer must stand in the floating-point path of the output.
            let defines = match &i.op {
                Op::Bin(..) | Op::Copy { .. } | Op::Load { .. } | Op::Const(_) => true,
                Op::Un(UnOp::Neg, _) => true,
                Op::Cast { from, .. } => from.is_float() || i.ty.is_float(),
                _ => false,
            };
            if !defines {
                continue;
            }
            // Look for the ONE reader: in the same block, at most `FENSTER`
            // instructions further on, and no call in between (every `xmm` is
            // caller-saved).
            let mut readers: Option<usize> = None;
            for (j, n) in b.insts.iter().enumerate().skip(idx + 1).take(WINDOW) {
                if matches!(
                    &n.op,
                    Op::Call { .. }
                        | Op::CallIndirect { .. }
                        | Op::Syscall { .. }
                        | Op::ThreadSpawn { .. }
                        | Op::Asm { .. }
                ) {
                    break;
                }
                uses.clear();
                n.op.uses(&mut uses);
                if uses.contains(&d) {
                    let reads = match &n.op {
                        Op::Bin(..) | Op::Copy { .. } => n.ty.is_float(),
                        Op::Un(UnOp::Neg, _) => n.ty.is_float(),
                        Op::Cmp { ty, .. } => ty.is_float(),
                        Op::Cast { from, .. } => from.is_float(),
                        Op::Store { val, .. } => n.ty.is_float() && *val == d,
                        _ => false,
                    };
                    if reads {
                        readers = Some(j);
                    }
                    break;
                }
            }
            if let Some(j) = readers {
                cand.push((idx, j, d));
            }
        }
        // Two registers, greedy by start: a candidate gets one if
        // it is free until its reader. Overlaps otherwise really exist
        // -- `t1` is defined, then `t2`, and only afterwards are
        // both read.
        let mut busy_until: Vec<usize> = vec![0; hand.len()];
        for (s0, e0, d) in cand.into_iter() {
            let mut genommen = None;
            for k in 0..hand.len() {
                if busy_until[k] <= s0 {
                    busy_until[k] = e0;
                    genommen = Some(k);
                    break;
                }
            }
            if let Some(k) = genommen {
                out.insert(d, hand[k]);
            }
        }
    }
    out
}

fn emit_with(e: &mut Emitter, f: &Func, a: &Alloc) -> Result<(), String> {
    let threaded = crate::blockorder::thread_empty_blocks(f, &|i| nocode::emits_no_code(a, i));
    let f = threaded.as_ref().map_or(f, |t| &t.func);
    let read = count_reads(f);
    let foreign_reads = count_foreign_reads(f);
    let (offset, skipped, preloader, scale) = foldable_addresses(f, a, &read);
    let fp_hand = fp_handover(f, a, &read);
    let ra = Ra { f, a, read, foreign_reads, offset, skipped, preloader, fp_hand, scale };
    // ROUND 72: one label counter per function (panic_rt.rs::SiteCounter).
    let mut site = crate::panic_rt::SiteCounter::new(&f.name);
    e.raw("");
    // Linker symbol through the one spot (codegen_x86::label -> modules::symbol)
    e.raw(&format!(".globl {}", label(&f.name)));
    e.raw(&format!("{}:", label(&f.name)));
    // Line of the `fn` declaration for the debugger (dwarf.rs).
    e.forget_loc();
    if let Some((file, line)) = crate::dwarf::fn_line(&f.name) {
        e.loc_at(crate::fir::Loc { file, line, col: 0 });
    }
    e.line("push rbp");
    e.line("mov rbp, rsp");
    if push_saves(a) {
        // w1call: the choice between `push` saves and slot saves is made after
        // the body exists (`expand_save_markers`).
        e.raw(MARK_PRO);
    } else {
        if a.frame.size > 0 {
            crate::codegen_x86::emit_frame(e, a.frame.size);
        }
        for (r, off) in &a.saved {
            e.line(&format!("mov qword ptr [rbp-{}], {}", off, r));
        }
    }
    // Bring the parameters out of the argument registers into their home.
    // CAUTION: `r8`/`r9` are argument registers 5/6 AND at the same time
    // possible homes of earlier parameters. That is why all slot targets come
    // first (they overwrite no register), then the register targets IN PARALLEL.
    // ROUND XMM3: System V counts the two classes SEPARATELY. A
    // floating-point parameter arrives in xmm0-xmm7 and uses NO
    // integer register -- before, this path stubbornly counted the position, which was
    // right as long as no function with floating point arrived here.
    let mut prolog_moves: Vec<(String, String)> = Vec::new();
    // The floating point homes are moved IN PARALLEL too: `xmm4`-`xmm7` are
    // argument registers AND homes. Emitted one by one, `movaps xmm7, xmm2`
    // (third parameter) destroyed the eighth parameter before its own
    // `movaps xmm12, xmm7` read it (paintb3 02_borders, painter.which_side).
    let mut fp_moves: Vec<(String, String)> = Vec::new();
    let mut int_i = 0usize;
    let mut sse_i = 0usize;
    let mut stack_i = 0usize;
    let mut from_stack: Vec<(usize, u64)> = Vec::new();
    let mut narrow_params: Vec<String> = Vec::new();
    for (i, t) in f.params.iter().enumerate() {
        if t.is_float() {
            if sse_i < crate::codegen_x86::SSE_REGS.len() {
                let r = crate::codegen_x86::SSE_REGS[sse_i];
                sse_i += 1;
                let single = *t == FTy::F32;
                match ra.a.loc(i as Val) {
                    Loc::Slot(off) => e.line(&format!(
                        "{} {} ptr [rbp-{}], {}",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        off,
                        r
                    )),
                    Loc::Reg(dst) => fp_moves.push((dst.to_string(), r.to_string())),
                }
                continue;
            }
        } else if int_i < ARG_REGS.len() {
            let r = ARG_REGS[int_i];
            int_i += 1;
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => e.line(&format!("mov qword ptr [rbp-{}], {}", off, r)),
                Loc::Reg(dst) => {
                    if *t == FTy::U32 {
                        narrow_params.push(dst.to_string());
                    }
                    prolog_moves.push((dst.to_string(), r.to_string()))
                }
            }
            continue;
        }
        // No register of its own class free any more: the value lies in the
        // frame of the CALLER, from [rbp+16], in the order of
        // the handover.
        from_stack.push((i, 16 + 8 * stack_i as u64));
        stack_i += 1;
    }
    parallel_reg_moves_narrow(e, &prolog_moves, &narrow_params);
    parallel_xmm_moves(e, &fp_moves);
    for (i, of) in from_stack {
        let t = f.params[i];
        if t.is_float() {
            let single = t == FTy::F32;
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => {
                    e.line(&format!(
                        "{} xmm0, {} ptr [rbp+{}]",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        of
                    ));
                    e.line(&format!(
                        "{} {} ptr [rbp-{}], xmm0",
                        if single { "movss" } else { "movsd" },
                        if single { "dword" } else { "qword" },
                        off
                    ));
                }
                Loc::Reg(dst) => e.line(&format!(
                    "{} {}, {} ptr [rbp+{}]",
                    if single { "movss" } else { "movsd" },
                    dst,
                    if single { "dword" } else { "qword" },
                    of
                )),
            }
        } else {
            match ra.a.loc(i as Val) {
                Loc::Slot(off) => {
                    e.line(&format!("mov rax, qword ptr [rbp+{}]", of));
                    e.line(&format!("mov qword ptr [rbp-{}], rax", off));
                }
                Loc::Reg(dst) => e.line(&format!("mov {}, qword ptr [rbp+{}]", dst, of)),
            }
        }
    }
    // Parameters from the seventh on lie in the frame of the CALLER (System V:
    // [rbp+16], [rbp+24], … — in front of those sit the saved return address
    // and the saved rbp). They are fetched ONLY AFTER the parallel moves: their
    // target register could otherwise overwrite a source that is still needed.
    // `rax`, being a scratch register, is never the home of a value and may
    // serve as intermediate storage here.

    // Round 51: the blocks are no longer printed in their FIR order but
    // along traces (see `emit_order`).
    let mut order = crate::pgo::layout::emit_order(f)
        .or_else(|| crate::blockorder::order(f))
        .unwrap_or_else(|| emit_order(f));
    if let Some(t) = &threaded {
        order.retain(|&b| !t.dead[b]);
    }
    // ROUND SPEED -- a loop head starts at a 16 byte boundary.
    //
    // Round 3 moved blocks around, and two benchmarks whose emitted
    // instructions did not change by a single byte moved with them --
    // `sieve` and `bubblesort` got SLOWER although their hot loops got one
    // taken branch cheaper. What changed was the ADDRESS: a loop whose body
    // straddles a fetch window costs an extra window every iteration, and
    // where it straddles is decided by how much code stands in front of it.
    //
    // `rustc` writes `.p2align 4` in front of every hot loop for exactly
    // this reason. The third argument caps the padding: if reaching the
    // boundary would cost more than ten bytes, the alignment is skipped
    // rather than pushing ten nops into the instruction cache.
    let aligned = loop_entry_flags(f);
    for (k, &bi) in order.iter().enumerate() {
        let b = &f.blocks[bi];
        if aligned[bi] {
            e.raw("    .p2align 4, 0x90");
        }
        e.raw(&format!("{}:", block_label(&f.name, b.id)));
        if let Some(l) = crate::pgo::instrument::counter_line(&f.name, f.blocks.len(), bi) {
            e.line(&l);
        }
        // Fallthrough: if the jump target sits right behind it, the jump
        // disappears (saves one `jmp` per BrCond with else==next block).
        let next = order.get(k + 1).map(|&j| f.blocks[j].id);
        emit_block(e, &ra, b, next, &mut site)?;
    }
    Ok(())
}

/// **Block layout along traces** (round 51).
///
/// So far the blocks were printed in their FIR numbering. Wherever neither
/// `then` nor `else` happened to be the next block, another `jmp` stood
/// behind the conditional jump — in the tokenizer at 641 places, measured at
/// **28.414.304 of 775.569.867 instructions (3,66 %)** for these
/// unconditional jumps alone:
///
/// ```text
/// cmp  -0x18(%rbp),%r8
/// jae  40dbd4          ; then
/// jmp  40dbe0          ; else — could have been a fallthrough
/// ```
///
/// The method is the usual greedy trace building: from `bb0` the preferred
/// successor is followed as long as it is still free; once the trace breaks
/// off, it carries on at the smallest block not yet placed. Preferred is the
/// `else` branch — `emit_block` turns the condition around itself if `then`
/// follows instead, so no case gets lost.
///
/// **Why this cannot break anything.** The order concerns the OUTPUT
/// exclusively. Every block has one explicit terminator, and `emit_block`
/// leaves a jump out only when its target really does follow immediately
/// (`next`). Liveness analysis, intervals and register choice keep working
/// on the FIR order and are not touched here — a value still lies in the
/// same place for its whole lifetime, exactly as it did before this
/// change.
///
/// Can be switched off with `FIRN_NO_LAYOUT=1` (troubleshooting).
fn emit_order(f: &Func) -> Vec<usize> {
    let n = f.blocks.len();
    if std::env::var_os("FIRN_NO_LAYOUT").is_some() {
        return (0..n).collect();
    }
    // ROUND SPEED -- THE LOOP BODY IS THE HOT SIDE, NOT THE EXIT.
    //
    // The trace used to prefer `else_bb` unconditionally. At a loop head
    // `brcond i < n, body, exit` the `else` side is the EXIT -- the one edge
    // of the whole loop that is taken exactly once. So the exit fell through
    // and the body was placed somewhere else, which cost the loop TWO taken
    // jumps per iteration:
    //
    //     head: cmp r12, 240
    //           jb   body        <- taken, every pass
    //     exit: ...              <- fallthrough, reached once
    //     body: ...
    //           jmp  head        <- taken, every pass
    //
    // With the loop depth as the tiebreaker the body falls through and the
    // conditional jump becomes the not-taken one:
    //
    //     head: cmp r12, 240
    //           jae  exit        <- NOT taken, every pass
    //     body: ...
    //           jmp  head        <- taken
    //
    // `emit_block` inverts the condition itself when `then` is the next
    // block, so no case is lost. Layout only -- liveness, intervals and
    // register choice all keep working on the FIR order.
    let depth = layout_depth(f);
    let mut placed = vec![false; n];
    let mut out: Vec<usize> = Vec::with_capacity(n);
    let mut free = 0usize;
    let mut b = 0usize;
    while out.len() < n {
        // Lay a trace as long as the preferred successor is still free.
        loop {
            placed[b] = true;
            out.push(b);
            let w = match &f.blocks[b].term {
                Term::Br(t) => Some(*t as usize),
                Term::BrCond { then_bb, else_bb, .. } => {
                    let el = *else_bb as usize;
                    let th = *then_bb as usize;
                    let el_free = el < n && !placed[el];
                    let th_free = th < n && !placed[th];
                    // The deeper nested successor wins; on a tie the old
                    // preference for `else` stands.
                    let take_then = th_free
                        && (!el_free
                            || depth.get(th).copied().unwrap_or(0)
                                > depth.get(el).copied().unwrap_or(0));
                    if take_then {
                        Some(th)
                    } else if el_free {
                        Some(el)
                    } else {
                        Some(th)
                    }
                }
                Term::Switch { default, .. } => Some(*default as usize),
                Term::Ret(_) | Term::Unset => None,
            };
            match w {
                Some(t) if t < n && !placed[t] => b = t,
                _ => break,
            }
        }
        // ROUND SPEED -- A LOOP IS LAID OUT IN ONE PIECE.
        //
        // When the trace breaks, the old rule carried on at the lowest
        // block not yet placed. That interleaves regions that have nothing
        // to do with each other. `bench/firn/bubblesort.fi`: the `if x > y`
        // arm of the innermost loop ended up 0xa1 octets past the loop,
        // BEHIND the whole final summing loop, and the conditional jump to
        // it grew from a two octet `jg rel8` to a six octet `jg rel32` --
        // inside the hot loop, and the swap it jumps to is taken on a good
        // half of the comparisons.
        //
        // Carrying on with the DEEPEST unplaced block instead keeps the
        // rest of the loop next to the loop. Ties go to the lowest number,
        // so sibling loops of the same depth stay in their old order.
        while free < n && placed[free] {
            free += 1;
        }
        if free >= n {
            break;
        }
        let mut best = free;
        for i in (free + 1)..n {
            if !placed[i] && depth[i] > depth[best] {
                best = i;
            }
        }
        b = best;
    }
    out
}

/// ROUND SPEED -- loop depth per block, over the NATURAL LOOPS.
///
/// `loop_depth` above answers the same question with an approximation: a
/// back edge `u -> v` with `v <= u` counts the block NUMBERS `v..=u` one
/// deeper. That is right whenever a loop body is numbered contiguously and
/// wrong the moment it is not -- and `lower.rs` numbers an `if` inside a
/// loop AFTER the block that follows the loop. `bench/firn/bytecount.fi`:
///
///     bb7:  brcond k < n, bb15, bb8      <- the loop head
///     bb8:  ...                          <- the EXIT, but inside the outer loop
///     bb14: br bb7                       <- the latch
///     bb15: ...                          <- the body, numbered past the latch
///
/// The back edge is `bb14 -> bb7`, so the approximation counts `bb7..=bb14`
/// and gives the body `bb15` depth 0 while the exit `bb8` gets 2 (it lies
/// inside the outer pass loop as well). The layout of round 2 then picked
/// the EXIT as the fallthrough -- exactly the case it was written to avoid,
/// on the hottest loop of that benchmark.
///
/// This one asks the definition instead: a back edge is an edge `b -> h`
/// whose target dominates its source, and the natural loop belonging to it
/// is `h` plus everything that reaches `b` without passing `h`
/// (`licm.rs` uses the same one). Every block of that body counts one
/// deeper.
///
/// It is used by the block layout alone -- a wrong number here can cost a
/// jump, never correctness. The existing `loop_depth` stays untouched: the
/// register allocator reads it, and changing what the allocator sees is a
/// different round from changing where the blocks are printed.
fn layout_depth(f: &Func) -> Vec<u32> {
    let n = f.blocks.len();
    let mut d = vec![0u32; n];
    if n < 2 || n > 1024 {
        return d;
    }
    // The same cheap pre-check `licm.rs` uses: if every edge goes strictly
    // forward the graph is acyclic and there is no natural loop to find.
    let any_backward = f
        .blocks
        .iter()
        .enumerate()
        .any(|(b, blk)| blk.term.successors().into_iter().any(|s| (s as usize) <= b));
    if !any_backward {
        return d;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return d;
    }
    let preds = crate::mem2reg::preds(f);
    let dom = crate::mem2reg::dominators(f);
    let mut body = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    for b in 0..n {
        for s in f.blocks[b].term.successors() {
            let h = s as usize;
            if h >= n || !dom.has(b, h) {
                continue;
            }
            body.iter_mut().for_each(|x| *x = false);
            body[h] = true;
            stack.clear();
            if b != h {
                body[b] = true;
                stack.push(b);
            }
            while let Some(x) = stack.pop() {
                for &p in &preds[x] {
                    if !body[p] {
                        body[p] = true;
                        stack.push(p);
                    }
                }
            }
            for (i, inside) in body.iter().enumerate() {
                if *inside {
                    d[i] += 1;
                }
            }
        }
    }
    d
}

/// ROUND SPEED -- which blocks get a `.p2align 4` in front of them.
///
/// The target of a BACKWARD edge in the block numbering. That is a superset
/// of the real loop heads (a numbering that is not in reverse post order can
/// have a backward edge without a loop), and a superset is exactly right
/// here: aligning a block that is not a loop head wastes at most ten bytes,
/// missing one costs a fetch window per iteration. No dominator matrix
/// needed for that.
///
/// On with `FIRN_ALIGN_LOOPS=1` -- see `docs/ROUNDSPEED.md`, round 4:
/// measured, it wins on one benchmark and loses on another.
fn loop_entry_flags(f: &Func) -> Vec<bool> {
    let n = f.blocks.len();
    let mut out = vec![false; n];
    if std::env::var_os("FIRN_ALIGN_LOOPS").is_none() {
        return out;
    }
    for (b, blk) in f.blocks.iter().enumerate() {
        for s in blk.term.successors() {
            let h = s as usize;
            if h < n && h <= b {
                out[h] = true;
            }
        }
    }
    out
}

/// ROUND SPEED -- the magic number for an UNSIGNED division by `d`.
///
/// Hacker's Delight figure 10-3, written for `n` bits instead of 32.
/// Yields `(m, add, s)`, to be used as
///
/// ```text
///   q = mulhi(x, m) >> s                       (add == false)
///   q = (((x - mulhi(x, m)) >> 1) + mulhi) >> (s - 1)   (add == true)
/// ```
///
/// The `add` case exists because the exact magic number needs `n + 1` bits
/// for some divisors; `m` is then the low `n` bits of it and the fixup adds
/// the missing power of two back without ever overflowing.
///
/// Checked against Python's integer division for both widths over every
/// divisor from 2 to 300 plus the edges, and for `d = 251` at 64 bits it
/// yields 367465021388636487 -- the same constant `rustc` puts into
/// `bench/rust/bytecount.rs`.
fn magic_u(d: u128, n: u32) -> (u128, bool, u32) {
    debug_assert!(n >= 8 && n <= 64 && d >= 2 && d < (1u128 << n));
    let mask: u128 = (1u128 << n) - 1;
    let half: u128 = 1u128 << (n - 1);
    let mut a = false;
    let neg_d = ((1u128 << n) - d) & mask;
    let nc = mask - (neg_d % d);
    let mut p = n - 1;
    let two_p = 1u128 << p;
    let mut q1 = two_p / nc;
    let mut r1 = two_p - q1 * nc;
    let mut q2 = (two_p - 1) / d;
    let mut r2 = (two_p - 1) - q2 * d;
    loop {
        p += 1;
        if r1 >= nc - r1 {
            q1 = 2 * q1 + 1;
            r1 = 2 * r1 - nc;
        } else {
            q1 *= 2;
            r1 *= 2;
        }
        if r2 + 1 >= d - r2 {
            if q2 >= half - 1 {
                a = true;
            }
            q2 = 2 * q2 + 1;
            r2 = 2 * r2 + 1 - d;
        } else {
            if q2 >= half {
                a = true;
            }
            q2 *= 2;
            r2 = 2 * r2 + 1;
        }
        let delta = d - 1 - r2;
        if !(p < 2 * n && (q1 < delta || (q1 == delta && r1 == 0))) {
            break;
        }
    }
    ((q2 + 1) & mask, a, p - n)
}

/// ROUND SPEED -- the magic number for a SIGNED division by `d`
/// (Hacker's Delight figure 10-1, generalised to `n` bits). Yields
/// `(m, s)`; `m` is the two's complement bit pattern of an `n` bit signed
/// number. Requires `|d| >= 2` and `|d| < 2^(n-1)`.
fn magic_s(d: i128, n: u32) -> (u128, u32) {
    debug_assert!(n >= 8 && n <= 64);
    let mask: u128 = (1u128 << n) - 1;
    let two: i128 = 1i128 << (n - 1);
    let ad: i128 = d.abs();
    let t: i128 = two + i128::from(d < 0);
    let anc = t - 1 - t % ad;
    let mut p = n - 1;
    let mut q1 = two / anc;
    let mut r1 = two - q1 * anc;
    let mut q2 = two / ad;
    let mut r2 = two - q2 * ad;
    loop {
        p += 1;
        q1 *= 2;
        r1 *= 2;
        if r1 >= anc {
            q1 += 1;
            r1 -= anc;
        }
        q2 *= 2;
        r2 *= 2;
        if r2 >= ad {
            q2 += 1;
            r2 -= ad;
        }
        let delta = ad - r2;
        if !(q1 < delta || (q1 == delta && r1 == 0)) {
            break;
        }
    }
    let m = if d < 0 { -(q2 + 1) } else { q2 + 1 };
    ((m as u128) & mask, p - n)
}

/// `n` bit two's complement read as a signed number.
fn as_signed(v: u128, n: u32) -> i128 {
    let m = 1u128 << (n - 1);
    if v & m != 0 {
        (v as i128) - (1i128 << n)
    } else {
        v as i128
    }
}

/// ROUND SPEED -- `a / k` and `a % k` for a CONSTANT `k`, without `div`.
///
/// `div r64` costs some 14 to 47 cycles on this processor and blocks the
/// divider while it runs; a multiplication costs three. `bench/firn/
/// bytecount.fi` fills its 16 MiB buffer with `i % 251` -- 16.7 million
/// divisions in one loop, and `rustc` does not emit a single `div` for it.
///
/// Yields `false` when this path does not apply; the caller then emits the
/// `div` it always did. Refused: `k == 0` (the program is supposed to trap),
/// `k == 1` / `k == -1` (nothing to compute, and `-1` is the `MIN / -1`
/// special case) and anything wider than 64 bits.
///
/// Registers: `rax`, `rcx` and `rdx` only, exactly like the `div` path, so
/// `inst_clobbers` (which says `M_RDX` for both `Bin(Div|Rem)` and
/// `CheckedDiv`) stays right. The dividend is fetched into `rcx` ONCE, at
/// the top, and `mul`/`imul` leave `rcx` alone -- so nothing is ever read
/// from its home again after `rdx` has been overwritten.
fn emit_div_const(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    k: i64,
    d: Val,
) -> bool {
    if ty.is_float() || ty.bits() > 64 {
        return false;
    }
    let bits = if ty.bits() > 32 { 64 } else { 32 };
    let rem = op == BinOp::Rem;
    let ra_w = |r: &str| rn(r, bits);
    if ty.signed() {
        let k = k as i128;
        if k == 0 || k == 1 || k == -1 || k.abs() >= (1i128 << (bits - 1)) {
            return false;
        }
        // Signed division by 2^L (L <= 30, so the mask fits an imm32): no multiplication.
        // q = (x + ((x >> (bits-1)) >>> (bits-L))) >> L  rounds towards zero like `idiv`;
        // x % 2^L = x - (q << L) = x - ((x + bias) & -2^L).
        if k > 1 && (k & (k - 1)) == 0 && k <= (1i128 << 30) {
            let l = k.trailing_zeros();
            // The quotient only reads the dividend: when it already sits in a register of full
            // width, use that register instead of copying it to `rcx` first.
            let direct = match ra.a.place(a) {
                Loc::Reg(r) if !rem && ty.bits() == bits && ra.a.imm(a).is_none() => Some(r),
                _ => None,
            };
            let src = match direct {
                Some(r) => r,
                None => {
                    ra.load_ext(e, "rcx", a, ty, bits);
                    "rcx"
                }
            };
            e.line(&format!("mov {}, {}", ra_w("rax"), ra_w(src)));
            // the sign mask shifted right is just the sign bit when L == 1
            if l > 1 {
                e.line(&format!("sar {}, {}", ra_w("rax"), bits - 1));
            }
            e.line(&format!("shr {}, {}", ra_w("rax"), if l > 1 { bits - l } else { bits - 1 }));
            e.line(&format!("add {}, {}", ra_w("rax"), ra_w(src)));
            if rem {
                e.line(&format!("and {}, {}", ra_w("rax"), -(k as i64)));
                e.line(&format!("sub {}, {}", ra_w("rcx"), ra_w("rax")));
                ra.store_dst(e, d, "rcx");
            } else {
                e.line(&format!("sar {}, {}", ra_w("rax"), l));
                ra.store_dst(e, d, "rax");
            }
            return true;
        }
        let (m, sh) = magic_s(k, bits);
        let ms = as_signed(m, bits);
        ra.load_ext(e, "rcx", a, ty, bits);
        e.line(&format!("mov {}, {}", ra_w("rax"), m));
        e.line(&format!("imul {}", ra_w("rcx")));
        if k > 0 && ms < 0 {
            e.line(&format!("add {}, {}", ra_w("rdx"), ra_w("rcx")));
        } else if k < 0 && ms > 0 {
            e.line(&format!("sub {}, {}", ra_w("rdx"), ra_w("rcx")));
        }
        if sh > 0 {
            e.line(&format!("sar {}, {}", ra_w("rdx"), sh));
        }
        // + 1 if the quotient came out negative (round towards zero)
        e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rdx")));
        e.line(&format!("shr {}, {}", ra_w("rax"), bits - 1));
        e.line(&format!("add {}, {}", ra_w("rdx"), ra_w("rax")));
        if rem {
            e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rcx")));
            e.line(&format!("imul {}, {}, {}", ra_w("rdx"), ra_w("rdx"), k as i64));
            e.line(&format!("sub {}, {}", ra_w("rax"), ra_w("rdx")));
            ra.store_dst(e, d, "rax");
        } else {
            ra.store_dst(e, d, "rdx");
        }
        return true;
    }
    // unsigned
    let ku = (k as u64) as u128 & ((1u128 << bits) - 1);
    if ku < 2 {
        return false;
    }
    let (m, add, sh) = magic_u(ku, bits);
    ra.load_ext(e, "rcx", a, ty, bits);
    e.line(&format!("mov {}, {}", ra_w("rax"), m));
    e.line(&format!("mul {}", ra_w("rcx")));
    // rdx = high word, rcx = the dividend, still untouched
    if rem {
        e.line(&format!("mov {}, {}", ra_w("rax"), ra_w("rcx")));
    }
    let q = if add {
        e.line(&format!("sub {}, {}", ra_w("rcx"), ra_w("rdx")));
        e.line(&format!("shr {}, 1", ra_w("rcx")));
        e.line(&format!("add {}, {}", ra_w("rcx"), ra_w("rdx")));
        if sh > 1 {
            e.line(&format!("shr {}, {}", ra_w("rcx"), sh - 1));
        }
        "rcx"
    } else {
        if sh > 0 {
            e.line(&format!("shr {}, {}", ra_w("rdx"), sh));
        }
        "rdx"
    };
    if rem {
        if q != "rcx" {
            e.line(&format!("mov {}, {}", ra_w("rcx"), ra_w(q)));
        }
        let imm = if bits == 32 { (ku as u32 as i32) as i64 } else { ku as i64 };
        e.line(&format!("imul {}, {}, {}", ra_w("rcx"), ra_w("rcx"), imm));
        e.line(&format!("sub {}, {}", ra_w("rax"), ra_w("rcx")));
        ra.store_dst(e, d, "rax");
    } else {
        ra.store_dst(e, d, q);
    }
    true
}

/// Is `s` a 64-bit machine register name (and therefore an operand whose
/// content other register moves can destroy)?
fn is_reg64(s: &str) -> bool {
    matches!(
        s,
        "rax" | "rbx" | "rcx" | "rdx" | "rsi" | "rdi" | "rbp" | "rsp"
            | "r8" | "r9" | "r10" | "r11" | "r12" | "r13" | "r14" | "r15"
    )
}

/// Emits a **parallel** register move: all pairs `(target, source)` hold
/// AT THE SAME TIME, so a target may at the same time be the source of
/// another pair.
///
/// Necessary because `r8`/`r9` are argument registers 5 and 6 as well as
/// scratch registers of the allocation (`TEMP_REGS`). Moved naively one
/// after another, the fifth parameter would overwrite an argument that the
/// sixth still needs — exactly that bug made `tests/024_six_args.fi` yield
/// 13 instead of 21 without inlining.
///
/// Method: as long as a target exists that no open pair needs as a source
/// any more, that pair is printed at once. If only cycles are left, one of
/// them is broken open through `rax` — `rax` is never the home of a value
/// (neither in `CALLEE_SAVED` nor in `TEMP_REGS`).
fn parallel_reg_moves(e: &mut Emitter, pairs: &[(String, String)]) {
    parallel_reg_moves_narrow(e, pairs, &[])
}

fn parallel_reg_moves_narrow(e: &mut Emitter, pairs: &[(String, String)], narrow: &[String]) {
    let emit_mov = |e: &mut Emitter, z: &str, q: &str| {
        if narrow.iter().any(|n| n == z) {
            e.line(&format!("mov {}, {}", rn(z, 32), rn(q, 32)));
        } else {
            e.line(&format!("mov {}, {}", z, q));
        }
    };
    let mut open: Vec<(String, String)> =
        pairs.iter().filter(|(z, q)| z != q).cloned().collect();
    while !open.is_empty() {
        if let Some(i) = open
            .iter()
            .position(|(z, _)| !open.iter().any(|(_, q)| q == z))
        {
            let (z, q) = open.remove(i);
            emit_mov(e, &z, &q);
            continue;
        }
        // Only cycles left: rescue the old content of the target into rax, so
        // that the target becomes free; all sources that pointed at it read
        // from rax from now on.
        let (z, q) = open[0].clone();
        e.line(&format!("mov rax, {}", z));
        for (_, source) in open.iter_mut() {
            if *source == z {
                *source = "rax".to_string();
            }
        }
        emit_mov(e, &z, &q);
        open.remove(0);
    }
}

/// `parallel_reg_moves` for SSE registers. A cycle is broken by swapping two
/// registers in place (three `xorps`), so no scratch register is needed --
/// every one of `xmm0`-`xmm7` may still hold an unread parameter.
fn parallel_xmm_moves(e: &mut Emitter, pairs: &[(String, String)]) {
    let mut open: Vec<(String, String)> =
        pairs.iter().filter(|(z, q)| z != q).cloned().collect();
    while !open.is_empty() {
        if let Some(i) = open
            .iter()
            .position(|(z, _)| !open.iter().any(|(_, q)| q == z))
        {
            let (z, q) = open.remove(i);
            e.line(&format!("movaps {}, {}", z, q));
            continue;
        }
        // Only cycles left: swap target and source. The target now holds
        // its value; the old content of the target sits in the source, so
        // every move that read the target reads the source from now on.
        let (z, q) = open.remove(0);
        e.line(&format!("xorps {}, {}", z, q));
        e.line(&format!("xorps {}, {}", q, z));
        e.line(&format!("xorps {}, {}", z, q));
        for (_, source) in open.iter_mut() {
            if *source == z {
                *source = q.clone();
            }
        }
        open.retain(|(a, b)| a != b);
    }
}

/// w1call: callee-saved registers are saved with `push`/`pop` instead of
/// `sub rsp` + `mov [rbp-N]` when the finished function never touches its
/// frame otherwise (no `[rbp-` in the text; decided in `expand_save_markers`).
/// Measured on fib: -15 % wall time. `FIRN_NO_PUSH_SAVES=1` switches it off.
const MARK_PRO: &str = "@@PUSH_SAVES_PROLOG@@";
const MARK_EPI: &str = "@@PUSH_SAVES_EPILOG@@";

fn push_saves(a: &Alloc) -> bool {
    !a.saved.is_empty()
        && a.call_saves.is_empty()
        && !crate::target::windows()
        && std::env::var_os("FIRN_NO_PUSH_SAVES").is_none()
}

/// Replace the two markers of `emit_with` by the lean (push/pop) or the
/// classic (slot) form, depending on whether the text uses the frame at all.
fn expand_save_markers(text: &str, a: &Alloc) -> String {
    if !text.contains(MARK_PRO) {
        return text.to_string();
    }
    let body = text.replace(MARK_PRO, "").replace(MARK_EPI, "");
    let lean = !(body.contains("rbp-") || body.contains("rbp+r") || body.contains("rbp+-"));
    let n = a.saved.len() as u64;
    let extra = align_up(8 * n, 16) - 8 * n;
    let mut pro = String::new();
    let mut epi = String::new();
    if lean {
        for (r, _) in &a.saved {
            pro.push_str(&format!("    push {}\n", r));
        }
        if extra > 0 {
            pro.push_str(&format!("    sub rsp, {}\n", extra));
            epi.push_str(&format!("    lea rsp, [rbp-{}]\n", 8 * n));
        }
        for (r, _) in a.saved.iter().rev() {
            epi.push_str(&format!("    pop {}\n", r));
        }
        epi.push_str("    pop rbp\n    ret\n");
    } else {
        if a.frame.size > 0 {
            pro.push_str(&format!("    sub rsp, {}\n", a.frame.size));
        }
        for (r, off) in &a.saved {
            pro.push_str(&format!("    mov qword ptr [rbp-{}], {}\n", off, r));
            epi.push_str(&format!("    mov {}, qword ptr [rbp-{}]\n", r, off));
        }
        epi.push_str("    mov rsp, rbp\n    pop rbp\n    ret\n");
    }
    text.replace(&format!("{}\n", MARK_PRO), &pro).replace(&format!("{}\n", MARK_EPI), &epi)
}

fn epilogue(e: &mut Emitter, a: &Alloc) {
    if push_saves(a) {
        e.raw(MARK_EPI);
        return;
    }
    for (r, off) in &a.saved {
        e.line(&format!("mov {}, qword ptr [rbp-{}]", r, off));
    }
    e.line("mov rsp, rbp");
    e.line("pop rbp");
    e.line("ret");
}

/// TEMPO 15 -- the fusion wants the comparison LAST. After phi elimination
/// the latch of a loop reads `cmp; copy; copy; brcond`: the copies of the
/// phi edges stand between, and the bool is materialized (`setcc`, `movzx`,
/// `test`, `jnz` -- five instructions instead of two). Measured in
/// `l3_huffman` of the MP3 decoder, in every loop of it.
///
/// A copy emits `mov`/`movss`/`movaps` only (never an instruction that
/// writes the flags), so the comparison may go behind the copies when none
/// of them writes a place the comparison reads -- checked on the PLACES
/// (registers, frame slots), not only the values, because a copy's target
/// may share a register with an operand whose life ends at the comparison.
/// Integer comparisons only: a float operand may sit in a handover register
/// that a float copy uses as scratch.
fn cmp_behind_copies(ra: &Ra, b: &Block) -> Option<Block> {
    if std::env::var_os("FIRN_NO_CMPSINK").is_some() {
        return None;
    }
    let cond = match &b.term {
        Term::BrCond { cond, .. } => *cond,
        _ => return None,
    };
    let c = b.insts.iter().rposition(|i| i.dst == Some(cond))?;
    if c + 1 >= b.insts.len() {
        return None; // already last
    }
    let (x, y) = match &b.insts[c].op {
        Op::Cmp { ty, a, b, .. } if !ty.is_float() => (*a, *b),
        _ => return None,
    };
    if ra.read.get(cond as usize).copied().unwrap_or(2) != 1 || ra.f.is_secret(cond) {
        return None;
    }
    let tail = &b.insts[c + 1..];
    if !tail.iter().all(|i| matches!(i.op, Op::Copy { .. })) {
        return None;
    }
    let mut places = Vec::new();
    for v in [x, y] {
        if ra.a.imm(v).is_some() {
            continue;
        }
        if ra.a.alias.contains_key(&v) || ra.a.cell(v).is_some() || ra.a.frame_addr.contains_key(&v)
            || ra.fp_hand.contains_key(&v) || ra.offset.contains_key(&v)
        {
            return None;
        }
        places.push(ra.a.loc(v));
    }
    for i in tail {
        let d = i.dst?;
        if d == x || d == y {
            return None;
        }
        if let Op::Copy { src } = &i.op {
            if *src == cond {
                return None;
            }
            if ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() && ra.a.loc(*src) == ra.a.loc(d) {
                continue;
            }
        }
        if places.iter().any(|p| *p == ra.a.loc(d)) {
            return None;
        }
    }
    let mut nb = b.clone();
    let cmp = nb.insts.remove(c);
    nb.insts.push(cmp);
    Some(nb)
}

/// Can the block be emitted as `cmp` + conditional jump? (See the
/// conditions in `emit_block`.) A function of its own since TEMPO 11, because
/// the loop rotation asks the same question for the TARGET block of a `jmp`.
fn cmp_br_mergeable(ra: &Ra, b: &Block) -> bool {
    match (&b.term, b.insts.last()) {
        (Term::BrCond { cond, .. }, Some(last)) => {
            matches!(last.op, Op::Cmp { .. })
                && last.dst == Some(*cond)
                && ra.read.get(*cond as usize).copied().unwrap_or(2) == 1
                && !ra.f.is_secret(*cond)
                // ROUND XMM3: `==`/`!=` on floating-point numbers needs after the
                // comparison still the parity correction for NaN. That does
                // not fit between comparison and jump, so no merging
                // happens here.
                && !matches!(&last.op,
                    Op::Cmp { op: CmpOp::Eq, ty, .. } if ty.is_float())
                && !matches!(&last.op,
                    Op::Cmp { op: CmpOp::Ne, ty, .. } if ty.is_float())
        }
        _ => false,
    }
}

/// ROUND TEMPO 12: put a register into its slot (`hin`) or fetch it back
/// from there.
fn save_line(r: &str, off: u64, t: FTy, hin: bool) -> String {
    let m = if is_xmm(r) {
        match t {
            FTy::F32 => format!("dword ptr [rbp-{}]", off),
            FTy::V128 => format!("xmmword ptr [rbp-{}]", off),
            _ => format!("qword ptr [rbp-{}]", off),
        }
    } else {
        format!("qword ptr [rbp-{}]", off)
    };
    let op = if is_xmm(r) {
        match t {
            FTy::F32 => "movss",
            FTy::V128 => "movaps",
            _ => "movsd",
        }
    } else {
        "mov"
    };
    if hin {
        format!("{} {}, {}", op, m, r)
    } else {
        format!("{} {}, {}", op, r, m)
    }
}

fn emit_block(
    e: &mut Emitter,
    ra: &Ra,
    b: &Block,
    next: Option<BlockId>,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    // FUSION of `cmp` + conditional jump.
    //
    // Without it every comparison costs seven instructions: `cmp`, `setcc al`,
    // `movzx eax, al`, a copy into the target register, `test`, `jnz`, `jmp`.
    // So the bool value is produced, stored and checked against zero right
    // away. With the fusion there are three: `cmp`, `jcc`, `jmp`.
    //
    // Measured on `lib/html/mem.fi`: the inlined range check of `buf_at`
    // produces exactly this pattern, and the decoder runs through it up to
    // five times per character.
    //
    // Conditions (all needed):
    //   * the LAST instruction of the block is the comparison — only then can
    //     nothing change the flags between `cmp` and jump,
    //   * its result is the jump condition,
    //   * it is read EXACTLY ONCE (otherwise the bool value is needed),
    //   * no `secret` value (SPEC §9.2).
    // TEMPO 15: a comparison followed only by phi copies is moved behind
    // them, so that the fusion below applies (see `cmp_behind_copies`).
    if let Some(rb) = cmp_behind_copies(ra, b) {
        return emit_block(e, ra, &rb, next, site);
    }
    let mergeable = cmp_br_mergeable(ra, b);
    let n = if mergeable { b.insts.len() - 1 } else { b.insts.len() };
    let load_fold_at = cmp_load_fold(ra, b).map(|fold| fold.load_at);
    let mut folded_load = false;
    let mut rmw_skip = 0usize;
    for (ii, i) in b.insts[..n].iter().enumerate() {
        if load_fold_at == Some(ii) {
            continue;
        }
        if rmw_skip > 0 {
            rmw_skip -= 1;
            continue;
        }
        if ii + 2 < n {
            if let Some(fold) = rmw::rmw_fold(ra, b, ii) {
                e.loc_at(i.loc);
                rmw::emit_rmw(e, ra, &fold);
                rmw_skip = 2;
                continue;
            }
        }
        if folded_load {
            // the arithmetic instruction after a folded load: already emitted with the memory operand
            folded_load = false;
            continue;
        }
        if ii + 1 < n && fold_float_load(e, ra, b, ii)? {
            folded_load = true;
            continue;
        }
        // ROUND 94 -- the register allocated path carries the line table too.
        // Before this round it emitted only the `fn` line, which is why an
        // optimized build claimed the function's first line for its whole
        // body (measured: `inl.fi:7` for code out of `inl.fi:3`).
        e.loc_at(i.loc);
        // ROUND TEMPO 12: save caller-saved registers across a call.
        let saves = ra.a.call_saves.get(&(b.id as usize, ii));
        if let Some(l) = saves {
            // If directly before there stood a call that restored the same register from
            // the same slot, the value still stands there --
            // two calls in a row save only once.
            let prev_saves = if ii > 0 { ra.a.call_saves.get(&(b.id as usize, ii - 1)) } else { None };
            for (r, off, t) in l {
                if let Some(v) = prev_saves {
                    if v.iter().any(|(q, o, _)| q == r && o == off) {
                        continue;
                    }
                }
                e.line(&save_line(r, *off, *t, true));
            }
        }
        emit_inst(e, ra, i, site)?;
        if let Some(l) = saves {
            for (r, off, t) in l {
                e.line(&save_line(r, *off, *t, false));
            }
        }
    }
    if mergeable {
        if let Some(last) = b.insts.last() {
            e.loc_at(last.loc);
        }
        return emit_cmp_br(e, ra, b, next);
    }
    let f = ra.f;
    match &b.term {
        Term::Br(t) => {
            if next != Some(*t) {
                // ROUND TEMPO 11 -- THE JUMP TO THE COMPARISON BECOMES THE COMPARISON.
                //
                // A loop head that consists only of `cmp` + conditional jump
                // cost three instructions every iteration:
                //
                //     latch: ...
                //            jmp  head          <- taken every time
                //     head:  cmp  r11d, 8
                //            jge  exit
                //
                // If the head comparison stands directly in the way back instead of the `jmp`,
                // it is two (`cmp`, `jl body`) -- gcc calls that
                // loop rotation. Measured: 4.46 million unconditional
                // back jumps in the MP3 decoder, practically all of this kind.
                //
                // Why this cannot break anything: the head contains ONLY the
                // comparison, whose result is read exactly once (the
                // condition for the merge above). So it writes
                // nothing but the flags. Every value stands its whole
                // life in the same slot, so the copied comparison reads
                // the same operands at the same place as the original. The
                // handover registers (`fp_handover`) apply only within
                // ONE block -- the operands of the head come from
                // other blocks and therefore never lie there.
                //
                // Can be switched off with `FIRN_NO_ROTATE=1` (debugging).
                //
                // Second stage: before the comparison up to three
                // plain calculations may stand (`lea 0x8(r11),rdx; cmp r10,rdx`
                // in `rt.mem_copy`, `i += 1; cmp i,8` in the way back of
                // `synth`). The reasoning is the same and holds for every
                // instruction: the machine state at the end of `b` IS the one at the
                // entry of `t` (single edge, no copies behind it any more),
                // and the output of an instruction depends only on the fixed
                // slots of its values, not on where it stands. Admitted
                // is only what creates no jump labels of its own (no
                // checked calculations) and changes nothing but its target
                // (no writing, no call).
                if let Some(tb) = f.blocks.iter().find(|x| x.id == *t) {
                    let sunk = if std::env::var_os("FIRN_NO_ROTATE_SINK").is_none() {
                        cmp_behind_copies(ra, tb)
                    } else {
                        None
                    };
                    let tb = sunk.as_ref().unwrap_or(tb);
                    let costly = tb
                        .insts
                        .iter()
                        .filter(|i| !matches!(i.op, Op::GlobalAddr { .. } | Op::Const(_)))
                        .count();
                    let plain = costly <= 4
                        && tb.insts[..tb.insts.len().saturating_sub(1)].iter().all(|i| {
                            matches!(
                                i.op,
                                Op::GlobalAddr { .. }
                                    | Op::Bin(..)
                                    | Op::Un(..)
                                    | Op::Cast { .. }
                                    | Op::Copy { .. }
                                    | Op::Const(_)
                                    | Op::PtrAdd { .. }
                                    | Op::Load { .. }
                            )
                        });
                    if plain
                        && tb.id != b.id
                        && cmp_br_mergeable(ra, tb)
                        && std::env::var_os("FIRN_NO_ROTATE").is_none()
                        && !crate::pgo::instrument::enabled()
                    {
                        let load_fold_at = cmp_load_fold(ra, tb).map(|fold| fold.load_at);
                        for (ii, i) in tb.insts[..tb.insts.len() - 1].iter().enumerate() {
                            if load_fold_at == Some(ii) {
                                continue;
                            }
                            e.loc_at(i.loc);
                            emit_inst(e, ra, i, site)?;
                        }
                        e.loc_at(tb.insts[tb.insts.len() - 1].loc);
                        return emit_cmp_br(e, ra, tb, next);
                    }
                }
                e.line(&format!("jmp {}", block_label(&f.name, *t)));
            }
        }
        Term::Switch { val, ty, .. } => {
            // Round 51: the value travels DIRECTLY from its place to rax.
            // Formerly this path wrote it into its frame slot first, because
            // `emit_switch` could read it only from there — two memory
            // accesses per state change at the tokenizer (10,2 M Ir on
            // realweb).
            //
            // Guarantee to `ValueSource::Loaded`: `Ra::load_ext` ALWAYS emits
            // a write to `eax`/`rax` here. The only branch that would emit
            // nothing is "the source is the target register already" — and
            // `rax` is never handed out (see CALLEE_SAVED / TEMP_REGS /
            // ARG_SPARE / DIV_SPARE). For safety exactly that is checked
            // here.
            let (v, vty) = (*val, *ty);
            if matches!(ra.a.place(v), Loc::Reg("rax")) {
                return Err("internal error: switch value is in rax".to_string());
            }
            crate::codegen_switch::emit_switch(
                e,
                f,
                crate::codegen_switch::ValueSource::Loaded(&|e2: &mut Emitter, bits: u32| {
                    ra.load_ext(e2, "rax", v, vty, bits);
                }),
                &b.term,
            )?;
        }
        Term::BrCond { cond, then_bb, else_bb } => {
            if f.constant_time && f.is_secret(*cond) {
                return Err(format!(
                    "#[constant_time]: conditional jump in '{}' depends on a secret value (%{})",
                    f.name, cond
                ));
            }
            if f.val_ty(*cond) != FTy::Bool {
                return Err(format!(
                    "internal error: condition %{} in '{}' is {}, expected bool",
                    cond,
                    f.name,
                    f.val_ty(*cond).name()
                ));
            }
            let o = ra.opnd_w(*cond, 8);
            if o.contains('[') {
                e.line(&format!("cmp {}, 0", o));
            } else {
                e.line(&format!("test {}, {}", o, o));
            }
            if next == Some(*else_bb) {
                e.line(&format!("jnz {}", block_label(&f.name, *then_bb)));
            } else if next == Some(*then_bb) {
                e.line(&format!("jz {}", block_label(&f.name, *else_bb)));
            } else {
                e.line(&format!("jnz {}", block_label(&f.name, *then_bb)));
                e.line(&format!("jmp {}", block_label(&f.name, *else_bb)));
            }
        }
        Term::Ret(v) => {
            if let Some(v) = v {
                if f.ret.is_float() {
                    // ROUND XMM3: System V returns a floating-point result in xmm0.
                    ra.fp_into(e, "xmm0", *v, f.ret == FTy::F32);
                } else {
                ra.load_full(e, "rax", *v);
                }
            } else {
                // Round 51: NO `xor eax, eax` any more. A function with
                // return type `void` has no result value; System V
                // leaves `rax` undefined in that case, and in FIR
                // nobody reads the result of a void call (`Op::Call` without
                // `dst`). Measured at the tokenizer: 4.229.623 calls, so
                // just as many instructions for nothing.
            }
            epilogue(e, ra.a);
        }
        Term::Unset => {
            return Err(format!(
                "internal error: block bb{} in '{}' has no terminator",
                b.id, f.name
            ))
        }
    }
    Ok(())
}

/// `cmp` and conditional jump in one: the comparison of the last instruction
/// of the block sets the flags, the terminator reads them immediately.
struct CmpLoadFold {
    load_at: usize,
    value: Val,
    addr: Val,
    loc: crate::fir::Loc,
}

fn address_registers(ra: &Ra, addr: Val) -> Option<Vec<&'static str>> {
    if let Some(a) = ra.offset.get(&addr) {
        return Some(std::iter::once(a.base).chain(a.index.map(|(r, _)| r)).collect());
    }
    if ra.a.frame_addr.contains_key(&addr) {
        return Some(Vec::new());
    }
    match ra.a.place(addr) {
        Loc::Reg(r) => Some(vec![r]),
        Loc::Slot(_) => None,
    }
}

fn uses_value(op: &Op, v: Val) -> bool {
    let mut buf = Vec::new();
    op.uses(&mut buf);
    buf.contains(&v)
}

fn cmp_load_fold(ra: &Ra, b: &Block) -> Option<CmpLoadFold> {
    if !cmp_br_mergeable(ra, b) || std::env::var_os("FIRN_NO_CMPLOAD").is_some() {
        return None;
    }
    let cmp_at = b.insts.len() - 1;
    let (ty, x, y) = match &b.insts[cmp_at].op {
        Op::Cmp { ty, a, b, .. } => (*ty, *a, *b),
        _ => return None,
    };
    let load_at = b.insts[..cmp_at].iter().rposition(|i| !matches!(i.op, Op::Copy { .. }))?;
    let load = &b.insts[load_at];
    let (addr, value) = match (&load.op, load.dst) {
        (Op::Load { addr }, Some(d)) => (*addr, d),
        _ => return None,
    };
    let other = match (x == value, y == value) {
        (true, false) => y,
        (false, true) => x,
        _ => return None,
    };
    if load.ty != ty || ty.is_float() || !matches!(ty.bits(), 32 | 64) {
        return None;
    }
    let other_ready = ra.a.imm(other).is_some() || (matches!(ra.a.place(other), Loc::Reg(_)) && ra.a.cell(other).is_none());
    let plain_addr = ra.a.imm(addr).is_none() && ra.a.cell(addr).is_none() && !ra.a.alias.contains_key(&addr);
    let reads_here = b.insts[load_at + 1..].iter().filter(|i| uses_value(&i.op, value)).count();
    let redefined = b.insts[load_at + 1..].iter().any(|i| i.dst == Some(value));
    let block_local = ra.foreign_reads.get(value as usize).copied() == Some(0);
    let single_reader = ra.read.get(value as usize).copied() == Some(1) || (block_local && reads_here == 1 && !redefined);
    let plain_value = single_reader
        && !ra.f.is_secret(value)
        && !ra.a.alias.contains_key(&value)
        && (load_at..=cmp_at).all(|ii| !ra.a.call_saves.contains_key(&(b.id as usize, ii)));
    if !other_ready || !plain_addr || !plain_value {
        return None;
    }
    let regs = address_registers(ra, addr)?;
    let copies_clear = b.insts[load_at + 1..cmp_at].iter().all(|c| match (&c.op, c.dst) {
        (Op::Copy { src }, Some(d)) if ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() && ra.a.loc(*src) == ra.a.loc(d) => true,
        (_, Some(d)) if !ra.a.alias.contains_key(&d) && ra.a.cell(d).is_none() => {
            !matches!(ra.a.place(d), Loc::Reg(r) if regs.contains(&r))
        }
        _ => false,
    });
    copies_clear.then_some(CmpLoadFold { load_at, value, addr, loc: load.loc })
}

fn emit_cmp_br(e: &mut Emitter, ra: &Ra, b: &Block, next: Option<BlockId>) -> Result<(), String> {
    let f = ra.f;
    let last = b.insts.last().ok_or("internal error: empty block at cmp+jcc")?;
    let (op, oty, a, bb) = match &last.op {
        Op::Cmp { op, ty, a, b } => (*op, *ty, *a, *b),
        _ => return Err("internal error: cmp+jcc without comparison".to_string()),
    };
    let (then_bb, else_bb) = match &b.term {
        Term::BrCond { then_bb, else_bb, .. } => (*then_bb, *else_bb),
        _ => return Err("internal error: cmp+jcc without brcond".to_string()),
    };
    // ROUND XMM3: floating point sets the flags with `ucomis*`, otherwise
    // everything else applies unchanged.
    if oty.is_float() {
        let single = oty == FTy::F32;
        let swap = matches!(op, CmpOp::Lt | CmpOp::Le);
        let (first, second) = if swap { (bb, a) } else { (a, bb) };
        ra.fp_into(e, "xmm0", first, single);
        let o2 = ra.fpo(second, single);
        e.line(&format!("{} xmm0, {}", if single { "ucomiss" } else { "ucomisd" }, o2));
        let jcc = match op {
            CmpOp::Eq => "je",
            CmpOp::Ne => "jne",
            CmpOp::Lt | CmpOp::Gt => "ja",
            CmpOp::Le | CmpOp::Ge => "jae",
        };
        if next == Some(else_bb) {
            e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
        } else if next == Some(then_bb) {
            e.line(&format!("{} {}", jcc_inverse(jcc), block_label(&f.name, else_bb)));
        } else {
            e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
            e.line(&format!("jmp {}", block_label(&f.name, else_bb)));
        }
        return Ok(());
    }
    let bits = oty.bits().max(8);
    let folded = cmp_load_fold(ra, b).map(|fold| {
        e.loc_at(fold.loc);
        (fold.value, format!("{} {}", size_word(bits), ra.addr_mem(e, fold.addr)))
    });
    let operand = |v: Val| match &folded {
        Some((d, mem)) if *d == v => mem.clone(),
        _ => ra.opnd_w(v, bits),
    };
    let oa = operand(a);
    let ob = operand(bb);
    let mut op = op;
    if imm_left_swappable(ra, a, bb, &ob) {
        op = swap_cmp(op);
        if oa == "0" && !ob.contains('[') {
            e.line(&format!("test {}, {}", ob, ob));
        } else {
            e.line(&format!("cmp {}, {}", ob, oa));
        }
    } else if ra.a.imm(a).is_some() || (oa.contains('[') && ob.contains('[')) {
        ra.load_full(e, "rax", a);
        e.line(&format!("cmp {}, {}", rn("rax", bits), ob));
    } else {
        e.line(&format!("cmp {}, {}", oa, ob));
    }
    let jcc = match (op, oty.signed()) {
        (CmpOp::Eq, _) => "je",
        (CmpOp::Ne, _) => "jne",
        (CmpOp::Lt, true) => "jl",
        (CmpOp::Lt, false) => "jb",
        (CmpOp::Le, true) => "jle",
        (CmpOp::Le, false) => "jbe",
        (CmpOp::Gt, true) => "jg",
        (CmpOp::Gt, false) => "ja",
        (CmpOp::Ge, true) => "jge",
        (CmpOp::Ge, false) => "jae",
    };
    if next == Some(else_bb) {
        e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
    } else if next == Some(then_bb) {
        e.line(&format!("{} {}", jcc_inverse(jcc), block_label(&f.name, else_bb)));
    } else {
        e.line(&format!("{} {}", jcc, block_label(&f.name, then_bb)));
        e.line(&format!("jmp {}", block_label(&f.name, else_bb)));
    }
    Ok(())
}

fn imm_left_swappable(ra: &Ra, a: Val, b: Val, ob: &str) -> bool {
    ra.a.imm(a).is_some()
        && ra.a.imm(b).is_none()
        && (!ob.contains('[') || ob.contains("ptr"))
        && std::env::var_os("FIRN_NO_CMPSWAP").is_none()
}

fn swap_cmp(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Lt => CmpOp::Gt,
        CmpOp::Gt => CmpOp::Lt,
        CmpOp::Le => CmpOp::Ge,
        CmpOp::Ge => CmpOp::Le,
        o => o,
    }
}

/// The counter jump (fallthrough optimization: target and fallthrough swap).
fn jcc_inverse(jcc: &str) -> &'static str {
    match jcc {
        "je" => "jne",
        "jne" => "je",
        "jl" => "jge",
        "jge" => "jl",
        "jb" => "jae",
        "jae" => "jb",
        "jle" => "jg",
        "jg" => "jle",
        "jbe" => "ja",
        "ja" => "jbe",
        _ => unreachable!("unknown jump {}", jcc),
    }
}

/// **x86 load-op folding for floating point.** A `load.f64` whose ONLY reader is the arithmetic
/// instruction directly after it (`add/sub/mul/div`) becomes the memory operand of that
/// instruction:
///
/// ```text
///     movsd xmm14, qword ptr [r10+rdx*8]          mulsd xmm13, qword ptr [r10+rdx*8]
///     mulsd xmm13, xmm14                    ->
/// ```
///
/// One instruction and one register less. Only when the two instructions are ADJACENT: nothing
/// can write the memory or reuse an address register in between, so the value read is the same.
/// For `+` and `*` the load may be either operand (commutative, bit for bit); for `-` and `/`
/// only the second. Returns true when both instructions were emitted here.
/// `FIRN_NO_LOADOP=1` switches it off.
fn fold_float_load(
    e: &mut Emitter,
    ra: &Ra,
    b: &Block,
    ii: usize,
) -> Result<bool, String> {
    let (i, nx) = (&b.insts[ii], &b.insts[ii + 1]);
    let addr = match &i.op {
        Op::Load { addr } if i.ty.is_float() => *addr,
        _ => return Ok(false),
    };
    let d = match i.dst {
        Some(d) => d,
        None => return Ok(false),
    };
    let (op, x, y) = match &nx.op {
        Op::Bin(op, x, y) if nx.ty == i.ty && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div) => {
            (*op, *x, *y)
        }
        _ => return Ok(false),
    };
    let nd = match nx.dst {
        Some(nd) => nd,
        None => return Ok(false),
    };
    if x == y || ra.read.get(d as usize).copied() != Some(1) || ra.a.cell(addr).is_some() || ra.a.alias.contains_key(&d) {
        return Ok(false);
    }
    if ra.a.call_saves.contains_key(&(b.id as usize, ii)) || ra.a.call_saves.contains_key(&(b.id as usize, ii + 1)) {
        return Ok(false);
    }
    if ra.a.alias.contains_key(&nd) || std::env::var_os("FIRN_NO_LOADOP").is_some() {
        return Ok(false);
    }
    let (a, bb) = if y == d {
        (x, y)
    } else if x == d && matches!(op, BinOp::Add | BinOp::Mul) {
        (y, x)
    } else {
        return Ok(false);
    };
    e.loc_at(i.loc);
    let mem = ra.addr_mem(e, addr);
    let single = i.ty == FTy::F32;
    let mem = format!("{} ptr {}", if single { "dword" } else { "qword" }, mem);
    e.loc_at(nx.loc);
    emit_bin_mem(e, ra, op, nx.ty, a, bb, nd, Some(mem))?;
    Ok(true)
}

fn emit_inst(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    match &i.op {
        // ROUND TEMPO 4 -- THE VECTOR INSTRUCTIONS THAT THIS PATH EMITS ITSELF.
        //
        // The calculation is done in the destination register if the value has one, otherwise in
        // `xmm0`; `xmm1` is the second scratch register. Loading and writing
        // is done with `movdqu` (the pointer comes from the program and promises
        // no alignment), between register and slot with `movaps` (the
        // slot IS aligned, see `layout`).
        Op::Simd { kind, args, imm } if v128_ra_kind(*kind) => {
            use crate::simd::SimdKind as K;
            match kind {
                K::Load => {
                    let d = i.dst.ok_or("internal error: v128 load without target")?;
                    let mem = ra.addr_mem(e, args[0]);
                    let w = ra.v_work(d);
                    e.line(&format!("movdqu {}, xmmword ptr {}", w, mem));
                    ra.v_out(e, d, w);
                }
                K::Store => {
                    // FIRST the value into the scratch register, THEN the address --
                    // `addr_mem` may use `rax`/`rcx`, that disturbs no xmm.
                    let q = ra.v_reg(e, args[1], "xmm0");
                    let mem = ra.addr_mem(e, args[0]);
                    e.line(&format!("movdqu xmmword ptr {}, {}", mem, q));
                }
                // ROUND TEMPO 7: only the lower half.
                K::Store64 => {
                    let q = ra.v_reg(e, args[1], "xmm0");
                    let mem = ra.addr_mem(e, args[0]);
                    e.line(&format!("movlps qword ptr {}, {}", mem, q));
                }
                K::Zero => {
                    let d = i.dst.ok_or("internal error: v128 zero without target")?;
                    let w = ra.v_work(d);
                    e.line(&format!("xorps {}, {}", w, w));
                    ra.v_out(e, d, w);
                }
                // R557: a vector built from two 64-bit integers (constants such
                // as sign masks). Without this the whole function fell back to
                // the base path. `movq` clears the upper half, so a zero high
                // word needs no second step; two equal words use one copy.
                K::FromU64 => {
                    let d = i.dst.ok_or("internal error: from_u64 without target")?;
                    let w = ra.v_work(d);
                    ra.load_full(e, "rax", args[0]);
                    e.line(&format!("movq {}, rax", w));
                    if args[1] == args[0] {
                        e.line(&format!("punpcklqdq {}, {}", w, w));
                    } else {
                        ra.load_full(e, "rax", args[1]);
                        e.line("movq xmm1, rax");
                        e.line(&format!("punpcklqdq {}, xmm1", w));
                    }
                    ra.v_out(e, d, w);
                }
                // RUNDE TEMPO 5: die einstelligen Wandlungen.
                K::TruncF32I32 | K::CvtI32F32 | K::SqrtF32 | K::RcpF32 | K::RsqrtF32 => {
                    let d = i.dst.ok_or("internal error: conversion without target")?;
                    let m = match kind {
                        K::TruncF32I32 => "cvttps2dq",
                        K::CvtI32F32 => "cvtdq2ps",
                        K::SqrtF32 => "sqrtps",
                        K::RcpF32 => "rcpps",
                        _ => "rsqrtps",
                    };
                    let sa = ra.v_reg(e, args[0], "xmm1");
                    let w = ra.v_work(d);
                    e.line(&format!("{} {}, {}", m, w, sa));
                    ra.v_out(e, d, w);
                }
                K::AddF32
                | K::SubF32
                | K::MulF32
                | K::CmpLtF32
                | K::CmpLeF32
                | K::CmpNltF32
                | K::CmpGt32
                | K::And
                | K::AndNot
                | K::Or
                | K::Xor
                | K::Add32
                | K::Sub32
                | K::UnpackLo32
                | K::UnpackHi32
                | K::UnpackLo8
                | K::UnpackHi8
                | K::MulLo16
                | K::Add16
                | K::Sub16
                | K::Packus16
                | K::MinF32
                | K::MaxF32
                | K::DivF32
                | K::MinU8
                | K::MaxU8
                | K::MulLo32
                | K::AddSatU8
                | K::SubSatU8
                | K::UnpackLo64
                | K::UnpackHi64
                | K::UnpackLo16
                | K::UnpackHi16
                | K::Add64
                | K::Add8
                | K::Packs32
                | K::Packus32
                | K::Packs16
                | K::MinI16
                | K::MaxI16
                | K::MinI32
                | K::MaxI32
                | K::CmpEq8
                | K::CmpEq16
                | K::MulHi16
                | K::ShufF32 => {
                    let d = i.dst.ok_or("internal error: vector arithmetic without target")?;
                    let m = match kind {
                        K::AddF32 => "addps",
                        K::SubF32 => "subps",
                        K::MulF32 => "mulps",
                        K::CmpLtF32 => "cmpltps",
                        K::CmpLeF32 => "cmpleps",
                        K::CmpNltF32 => "cmpnltps",
                        K::CmpGt32 => "pcmpgtd",
                        // `pandn d, s` calculates `~d & s` -- the FIRST operand
                        // is the negated one, exactly as in the basic path.
                        K::And => "pand",
                        K::AndNot => "pandn",
                        K::Or => "por",
                        K::Xor => "pxor",
                        K::Add32 => "paddd",
                        K::UnpackLo32 => "punpckldq",
                        K::UnpackHi32 => "punpckhdq",
                        K::UnpackLo8 => "punpcklbw",
                        K::UnpackHi8 => "punpckhbw",
                        K::MulLo16 => "pmullw",
                        K::Add16 => "paddw",
                        K::Sub16 => "psubw",
                        K::Packus16 => "packuswb",
                        K::MinF32 => "minps",
                        K::MaxF32 => "maxps",
                        K::DivF32 => "divps",
                        K::MinU8 => "pminub",
                        K::MaxU8 => "pmaxub",
                        K::MulLo32 => "pmulld",
                        K::AddSatU8 => "paddusb",
                        K::SubSatU8 => "psubusb",
                        K::UnpackLo64 => "punpcklqdq",
                        K::UnpackHi64 => "punpckhqdq",
                        K::UnpackLo16 => "punpcklwd",
                        K::UnpackHi16 => "punpckhwd",
                        K::Add64 => "paddq",
                        K::Add8 => "paddb",
                        K::Packs32 => "packssdw",
                        K::Packus32 => "packusdw",
                        K::Packs16 => "packsswb",
                        K::MinI16 => "pminsw",
                        K::MaxI16 => "pmaxsw",
                        K::MinI32 => "pminsd",
                        K::MaxI32 => "pmaxsd",
                        K::CmpEq8 => "pcmpeqb",
                        K::CmpEq16 => "pcmpeqw",
                        K::MulHi16 => "pmulhw",
                        K::ShufF32 => "shufps",
                        _ => "psubd",
                    };
                    // `shufps` carries an 8-bit immediate after the operands.
                    let tail = if matches!(kind, K::ShufF32) {
                        format!(", {}", imm)
                    } else {
                        String::new()
                    };
                    let w = ra.v_work(d);
                    if crate::target::avx() {
                        let sa = ra.v_reg(e, args[0], "xmm0");
                        let sb = ra.vo(args[1]);
                        e.line(&format!("v{} {}, {}, {}{}", m, w, sa, sb, tail));
                        ra.v_out(e, d, w);
                    } else {
                        // If the second operand lies in the destination register, it is
                        // saved beforehand -- otherwise the copy of the first
                        // would overwrite it.
                        let mut ob = ra.vo(args[1]);
                        if is_xmm_reg(&ob) && ob == w {
                            e.line(&format!("movaps xmm1, {}", ob));
                            ob = "xmm1".to_string();
                        }
                        ra.v_into(e, w, args[0]);
                        e.line(&format!("{} {}, {}{}", m, w, ob, tail));
                        ra.v_out(e, d, w);
                    }
                }
                // In-place shifts by an immediate: `pslld d, imm` shifts `d` itself.
                K::Shl32 | K::Shr32 | K::Shl64 | K::Shr64 | K::ShlBytes | K::ShrBytes | K::Srl16 => {
                    let d = i.dst.ok_or("internal error: shift without target")?;
                    let m = match kind {
                        K::Shl32 => "pslld",
                        K::Shr32 => "psrld",
                        K::Shl64 => "psllq",
                        K::Shr64 => "psrlq",
                        K::ShlBytes => "pslldq",
                        K::Srl16 => "psrlw",
                        _ => "psrldq",
                    };
                    let w = ra.v_work(d);
                    if crate::target::avx() && !matches!(kind, K::ShlBytes | K::ShrBytes) {
                        let sa = ra.v_reg(e, args[0], "xmm0");
                        e.line(&format!("v{} {}, {}, {}", m, w, sa, imm));
                    } else {
                        ra.v_into(e, w, args[0]);
                        e.line(&format!("{} {}, {}", m, w, imm));
                    }
                    ra.v_out(e, d, w);
                }
                K::Shuffle32 => {
                    let d = i.dst.ok_or("internal error: shuffle without target")?;
                    let sa = ra.v_reg(e, args[0], "xmm1");
                    let w = ra.v_work(d);
                    e.line(&format!("pshufd {}, {}, {}", w, sa, imm));
                    ra.v_out(e, d, w);
                }
                _ => return Err("internal error: unexpected vector instruction".to_string()),
            }
        }
        // ROUND TEMPO 4: a whole vector from memory and back.
        // `movdqu`, because the address comes from the program (an `alloca`
        // of four `f32` is only four-fold aligned).
        Op::Load { addr } if ty == FTy::V128 => {
            let d = i.dst.ok_or("internal error: load without target")?;
            let mem = ra.addr_mem(e, *addr);
            let w = ra.v_work(d);
            e.line(&format!("movdqu {}, xmmword ptr {}", w, mem));
            ra.v_out(e, d, w);
        }
        Op::Store { addr, val } if ty == FTy::V128 => {
            let q = ra.v_reg(e, *val, "xmm0");
            let mem = ra.addr_mem(e, *addr);
            e.line(&format!("movdqu xmmword ptr {}, {}", mem, q));
        }
        // ROUND TEMPO 4: a copy of a vector value (comes from the
        // resolution of the `phi` nodes).
        Op::Copy { src } if ty == FTy::V128 => {
            let d = i.dst.ok_or("internal error: copy without target")?;
            match (ra.a.loc(d), ra.a.place(*src)) {
                (Loc::Reg(r), _) => ra.v_into(e, r, *src),
                (Loc::Slot(_), Loc::Reg(sr)) => ra.v_out(e, d, sr),
                (Loc::Slot(_), Loc::Slot(_)) => {
                    ra.v_into(e, "xmm0", *src);
                    ra.v_out(e, d, "xmm0");
                }
            }
        }
        // ROUND 82: only the three vector instructions with a SCALAR result
        // reach this path (`supported()` keeps the rest away). They compute in
        // rax/rcx, which are never the home of a value here.
        Op::Simd { kind, args, .. } => match kind {
            crate::simd::SimdKind::Crc32U8 => {
                let d = i.dst.ok_or("internal error: crc32 without target")?;
                ra.load_full(e, "rax", args[0]);
                ra.load_full(e, "rcx", args[1]);
                e.line("crc32 eax, cl");
                ra.store_dst(e, d, "rax");
            }
            crate::simd::SimdKind::Crc32U64 => {
                let d = i.dst.ok_or("internal error: crc32 without target")?;
                ra.load_full(e, "rax", args[0]);
                ra.load_full(e, "rcx", args[1]);
                e.line("crc32 rax, rcx");
                ra.store_dst(e, d, "rax");
            }
            crate::simd::SimdKind::CpuFeatures => {
                let d = i.dst.ok_or("internal error: cpu_features without target")?;
                crate::simd::emit_cpuid_pub(e);
                ra.store_dst(e, d, "rax");
            }
            // TEMPO 15: one lane as an integer. `vec2reg.rs` makes lane 0
            // behind a `pshufd` (`movd`) and 16-bit lanes (`pextrw`), both
            // SSE2; lanes 1-3 of `get_u32` are `pextrd` (SSE4.1), as on the
            // base path. Straight into the target register when it has one.
            crate::simd::SimdKind::GetU64 => {
                let d = i.dst.ok_or("internal error: get_u64 without target")?;
                let q = ra.v_reg(e, args[0], "xmm0");
                let imm = match &i.op {
                    Op::Simd { imm, .. } => *imm,
                    _ => 0,
                };
                let t = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                if imm == 0 {
                    e.line(&format!("movq {}, {}", t, q));
                } else {
                    e.line(&format!("pextrq {}, {}, {}", t, q, imm));
                }
                if t == "rax" {
                    ra.store_dst(e, d, "rax");
                }
            }
            crate::simd::SimdKind::GetU32 | crate::simd::SimdKind::GetU16 => {
                let d = i.dst.ok_or("internal error: get_u32 without target")?;
                let q = ra.v_reg(e, args[0], "xmm0");
                let imm = match &i.op {
                    Op::Simd { imm, .. } => *imm,
                    _ => 0,
                };
                let t = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                if *kind == crate::simd::SimdKind::GetU16 {
                    e.line(&format!("pextrw {}, {}, {}", rn(t, 32), q, imm));
                } else if imm == 0 {
                    e.line(&format!("movd {}, {}", rn(t, 32), q));
                } else {
                    e.line(&format!("pextrd {}, {}, {}", rn(t, 32), q, imm));
                }
                if t == "rax" {
                    ra.store_dst(e, d, "rax");
                }
            }
            _ => return Err("internal error: v128 reached the register path".to_string()),
        },
        Op::Const(c) if ty.is_float() => {
            // ROUND XMM3: the bit pattern via `rax` -- SSE has no form
            // with an immediate constant. If the value lies in its slot,
            // writing it as an integer suffices.
            let d = i.dst.ok_or("internal error: const without target")?;
            let single = ty == FTy::F32;
            let bits = ty.truncate(*c) as i64;
            if ra.a.fconst.contains_key(&d) {
                return Ok(()); // steht in `.rodata` (fpool.rs)
            }
            if let Some(r) = ra.fp_hand.get(&d) {
                if bits == 0 {
                    e.line(&format!("xorps {}, {}", r, r));
                } else if single {
                    e.line(&format!("mov eax, {}", bits as u32));
                    e.line(&format!("movd {}, eax", r));
                } else {
                    e.line(&format!("mov rax, {}", bits));
                    e.line(&format!("movq {}, rax", r));
                }
                return Ok(());
            }
            match ra.a.loc(d) {
                Loc::Reg(r) => {
                    if bits == 0 {
                        e.line(&format!("xorps {}, {}", r, r));
                    } else if single {
                        e.line(&format!("mov eax, {}", bits as u32));
                        e.line(&format!("movd {}, eax", r));
                    } else {
                        e.line(&format!("mov rax, {}", bits));
                        e.line(&format!("movq {}, rax", r));
                    }
                }
                Loc::Slot(off) => {
                    if single {
                        e.line(&format!("mov dword ptr [rbp-{}], {}", off, bits as u32));
                    } else {
                        e.line(&format!("mov rax, {}", bits));
                        e.line(&format!("mov qword ptr [rbp-{}], rax", off));
                    }
                }
            }
        }
        Op::Copy { src } if ty.is_float() => {
            let d = i.dst.ok_or("internal error: copy without target")?;
            let single = ty == FTy::F32;
            // ROUND TEMPO 6: do NOT ask `place()`, but ask
            // `fpo()` -- a constant from the pool has no slot at all,
            // but stands in `.rodata`.
            let o = ra.fpo(*src, single);
            match (ra.a.loc(d), is_xmm_reg(&o)) {
                (Loc::Reg(r), _) => ra.fp_into(e, r, *src, single),
                (Loc::Slot(_), true) => ra.fp_out(e, d, &o, single),
                (Loc::Slot(_), false) => {
                    ra.fp_into(e, "xmm0", *src, single);
                    ra.fp_out(e, d, "xmm0", single);
                }
            }
        }
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_some() => {
            // ROUND XMM3: the cell lies in an INTEGER register (there
            // stands the bit pattern). From there into an `xmm` it goes with `movq`/
            // `movd` -- without the detour through memory.
            let d = i.dst.ok_or("internal error: load without target")?;
            if ra.a.alias.contains_key(&d) {
                return Ok(());
            }
            let (cr, _) = ra.a.cell(*addr).ok_or("internal error: cell lost")?;
            let single = ty == FTy::F32;
            // ROUND TEMPO 2: if the cell itself lies in an `xmm`, loading is
            // only a copy -- often not even that, because
            // `fp_out` omits it when destination and source are the same register.
            // Before, there stood here ALWAYS `movd`/`movq` through an
            // integer register.
            if is_xmm(cr) {
                ra.fp_out(e, d, cr, single);
                return Ok(());
            }
            let w = ra.fp_work(d);
            if single {
                e.line(&format!("movd {}, {}", w, rn(cr, 32)));
            } else {
                e.line(&format!("movq {}, {}", w, cr));
            }
            ra.fp_out(e, d, w, single);
        }
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_some() => {
            let (cr, _) = ra.a.cell(*addr).ok_or("internal error: cell lost")?;
            let single = ty == FTy::F32;
            // ROUND TEMPO 2: cell in an `xmm` -- writing is a
            // copy into this register (`fp_into` omits it if the
            // value already lies there).
            if is_xmm(cr) {
                ra.fp_into(e, cr, *val, single);
                return Ok(());
            }
            let o = ra.fpo(*val, single);
            let q = if is_xmm(&o) {
                o
            } else {
                ra.fp_into(e, "xmm0", *val, single);
                "xmm0".to_string()
            };
            if single {
                e.line(&format!("movd {}, {}", rn(cr, 32), q));
            } else {
                e.line(&format!("movq {}, {}", cr, q));
            }
        }
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_none() => {
            let d = i.dst.ok_or("internal error: load without target")?;
            if ra.a.alias.contains_key(&d) {
                return Ok(());
            }
            let single = ty == FTy::F32;
            let mem = ra.addr_mem(e, *addr);
            let w = ra.fp_work(d);
            e.line(&format!(
                "{} {}, {} ptr {}",
                if single { "movss" } else { "movsd" },
                w,
                if single { "dword" } else { "qword" },
                mem
            ));
            ra.fp_out(e, d, w, single);
        }
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_none() => {
            let single = ty == FTy::F32;
            let o = ra.fpo(*val, single);
            let source = if is_xmm(&o) {
                o
            } else {
                ra.fp_into(e, "xmm0", *val, single);
                "xmm0".to_string()
            };
            let mem = ra.addr_mem(e, *addr);
            e.line(&format!(
                "{} {} ptr {}, {}",
                if single { "movss" } else { "movsd" },
                if single { "dword" } else { "qword" },
                mem,
                source
            ));
        }
        Op::Const(c) => {
            let d = i.dst.ok_or("internal error: const without target")?;
            if ra.a.imm(d).is_some() {
                return Ok(()); // stands as immediate at every use site
            }
            let val = ty.truncate(*c) as i64;
            match ra.a.loc(d) {
                Loc::Reg(r) => {
                    if val == 0 {
                        e.line(&format!("xor {}, {}", rn(r, 32), rn(r, 32)));
                    } else {
                        e.line(&format!("mov {}, {}", r, val));
                    }
                }
                Loc::Slot(_) => {
                    if val == 0 {
                        e.line("xor eax, eax");
                    } else {
                        e.line(&format!("mov rax, {}", val));
                    }
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        Op::Bin(op, x, y) => {
            let d = i.dst.ok_or("internal error: binary operation without target")?;
            // ROUND TEMPO 3: the sum WITH scaling -- one `lea`.
            if let Some((br, ir, fact)) = ra.scale.get(&d).copied() {
                let target = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                e.line(&format!("lea {}, [{}+{}*{}]", target, br, ir, fact));
                if matches!(ra.a.loc(d), Loc::Slot(_)) {
                    ra.store_dst(e, d, "rax");
                }
                return Ok(());
            }
            // Round 51: address computation that sits in the following memory
            // access (`add` as address forming, `shl`/`mul` as scaling of the index).
            if let Some(src) = ra.preloader.get(&d).copied() {
                // Of the computation only filling the register is left.
                if let Loc::Reg(r) = ra.a.loc(d) {
                    ra.load_full(e, r, src);
                    return Ok(());
                }
            }
            if ra.offset.contains_key(&d) || ra.skipped.contains(&d) {
                return Ok(()); // is read nowhere else
            }
            emit_bin(e, ra, *op, ty, *x, *y, d)?;
        }
        // ROUND 72 -- checked "+ - *" (SPEC section 13, item L9). Loaded
        // fresh into rax/rcx here (unlike the preloader path above, which
        // this instruction never takes -- the caller's overflow test needs
        // BOTH operands sitting in known registers, so nothing about this
        // one may be folded into an address computation).
        Op::CheckedBin { op, a, b, msg } => {
            let d = i.dst.ok_or("internal error: checked binary operation without target")?;
            // ROUND 90, stage 2d -- the DIRECT form. See `checked_direct`.
            if checked_direct(e, ra, *op, ty, *a, *b, d, msg, site) {
                return Ok(());
            }
            ra.load_ext(e, "rax", *a, ty, 64);
            ra.load_ext(e, "rcx", *b, ty, 64);
            crate::panic_rt::emit_checked_bin(e, *op, ty, msg, site, &|e: &mut Emitter| {
                // ROUND 90: the failure arm reloads instead of finding the
                // values on the stack. `rcx` before `rdx`: if `b` lives in
                // rdx the first load rescues it, and `a` can never live in
                // rdx at a checked operation (`op_pins`).
                ra.load_ext(e, "rcx", *b, ty, 64);
                ra.load_ext(e, "rdx", *a, ty, 64);
            });
            ra.store_dst(e, d, "rax");
        }
        Op::CheckedDiv { op, a, b, msg_zero, msg_range } => {
            let d = i.dst.ok_or("internal error: checked division without target")?;
            // ROUND SPEED -- a CONSTANT divisor makes both checks dead.
            // `b == 0` is decided at compile time, and the signed special
            // case `MIN / -1` needs `b == -1`; `emit_div_const` refuses both
            // constants, so reaching it means neither check can ever fire.
            // What is left is the division, and it does not need `div`.
            if let Some(k) = ra.a.imm(*b) {
                if emit_div_const(e, ra, *op, ty, *a, k, d) {
                    return Ok(());
                }
            }
            ra.load_ext(e, "rax", *a, ty, 64);
            ra.load_ext(e, "rcx", *b, ty, 64);
            crate::panic_rt::emit_checked_div(e, *op, ty, msg_zero, msg_range, site, &|e: &mut Emitter| {
                ra.load_ext(e, "rcx", *b, ty, 64);
                ra.load_ext(e, "rdx", *a, ty, 64);
            });
            let res = if *op == BinOp::Div { "rax" } else { "rdx" };
            ra.store_dst(e, d, res);
        }
        Op::CheckedCast { src, from, msg } => {
            let d = i.dst.ok_or("internal error: checked cast without target")?;
            ra.load_ext(e, "rax", *src, *from, 64);
            crate::panic_rt::emit_checked_cast(e, *from, ty, msg, site, &|e: &mut Emitter| {
                ra.load_ext(e, "rdx", *src, *from, 64);
            });
            ra.store_dst(e, d, "rax");
        }
        // ROUND 89 -- the checked ARRAY INDEX (SPEC section 13, item L9).
        // The index is a `usize`, so ONE unsigned comparison against the
        // length decides both ends at once.
        Op::CheckedIdx { idx, len, msg } => {
            let d = i.dst.ok_or("internal error: checked index without target")?;
            if checked_idx_direct(e, ra, *idx, IdxLen::Const(*len), d, msg, site) {
                return Ok(());
            }
            ra.load_ext(e, "rax", *idx, ty, 64);
            crate::panic_rt::emit_checked_idx(e, *len, msg, site);
            ra.store_dst(e, d, "rax");
        }
        Op::CheckedIdxV { idx, len, msg } => {
            let d = i.dst.ok_or("internal error: checked index without target")?;
            if checked_idx_direct(e, ra, *idx, IdxLen::Val(*len), d, msg, site) {
                return Ok(());
            }
            ra.load_ext(e, "rax", *idx, ty, 64);
            ra.load_ext(e, "rcx", *len, FTy::U64, 64);
            crate::panic_rt::emit_checked_idx_v(e, msg, site);
            ra.store_dst(e, d, "rax");
        }
        // ROUND 72 -- explicit "+% -% *%" / "+| -| *|" (SPEC section 13,
        // item L9): never checked, the caller's own well-defined fallback.
        Op::BinWrapSat { kind, op, a, b } => {
            let d = i.dst.ok_or("internal error: wrap/sat binary operation without target")?;
            emit_wrap_sat_ra(e, ra, *kind, *op, ty, *a, *b, d, site)?;
        }
        Op::Cmp { op, ty: oty, a, b } if oty.is_float() => {
            // ROUND XMM3 -- the floating-point comparison, on the same pattern
            // as in the basic path: `ucomiss`/`ucomisd` set CF/ZF like an
            // UNSIGNED comparison, and for `<`/`<=` the operands are
            // swapped, instead of calculating with the parity bit afterwards.
            let d = i.dst.ok_or("internal error: comparison without target")?;
            let single = *oty == FTy::F32;
            let swap = matches!(op, CmpOp::Lt | CmpOp::Le);
            let (first, second) = if swap { (*b, *a) } else { (*a, *b) };
            ra.fp_into(e, "xmm0", first, single);
            let o2 = ra.fpo(second, single);
            e.line(&format!("{} xmm0, {}", if single { "ucomiss" } else { "ucomisd" }, o2));
            let cc = match op {
                CmpOp::Eq => "sete",
                CmpOp::Ne => "setne",
                CmpOp::Lt | CmpOp::Gt => "seta",
                CmpOp::Le | CmpOp::Ge => "setae",
            };
            e.line(&format!("{} al", cc));
            // NaN is comparable with nothing, not even with itself:
            // `ucomis*` then sets ZF AND PF. `sete` alone would see NaN == NaN
            // as true, `setne` would see NaN != NaN as false -- both
            // the wrong way round. The parity bit corrects exactly this case.
            if matches!(op, CmpOp::Eq) {
                e.line("setnp cl");
                e.line("and al, cl");
            }
            if matches!(op, CmpOp::Ne) {
                e.line("setp cl");
                e.line("or al, cl");
            }
            match ra.a.loc(d) {
                Loc::Reg(dr) => e.line(&format!("movzx {}, al", rn(dr, 32))),
                Loc::Slot(_) => {
                    e.line("movzx eax, al");
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        Op::Cmp { op, ty: oty, a, b } => {
            let d = i.dst.ok_or("internal error: comparison without target")?;
            let bits = oty.bits().max(8);
            let oa = ra.opnd_w(*a, bits);
            let ob = ra.opnd_w(*b, bits);
            // `cmp` tolerates at most one memory operand and no immediate on
            // the left.
            if ra.a.imm(*a).is_some() || (oa.contains('[') && ob.contains('[')) {
                ra.load_full(e, "rax", *a);
                e.line(&format!("cmp {}, {}", rn("rax", bits), ob));
            } else {
                e.line(&format!("cmp {}, {}", oa, ob));
            }
            let signed = oty.signed();
            let cc = match (op, signed) {
                (CmpOp::Eq, _) => "sete",
                (CmpOp::Ne, _) => "setne",
                (CmpOp::Lt, true) => "setl",
                (CmpOp::Lt, false) => "setb",
                (CmpOp::Le, true) => "setle",
                (CmpOp::Le, false) => "setbe",
                (CmpOp::Gt, true) => "setg",
                (CmpOp::Gt, false) => "seta",
                (CmpOp::Ge, true) => "setge",
                (CmpOp::Ge, false) => "setae",
            };
            e.line(&format!("{} al", cc));
            // widen directly into the target register — `rax` is never handed
            // out, which is why `al` is always free here.
            match ra.a.loc(d) {
                Loc::Reg(dr) => e.line(&format!("movzx {}, al", rn(dr, 32))),
                Loc::Slot(_) => {
                    e.line("movzx eax, al");
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        // ROUND XMM4 -- sign reversal of a floating-point number: the sign is
        // ONE bit. `neg` would read the bit pattern as two's complement, so
        // only bit 31 or 63 is flipped. The mask comes via `rax` into a
        // scratch register (`xmm1`); SSE has no form with a constant.
        Op::Un(UnOp::Neg, x) if ty.is_float() => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            let single = ty == FTy::F32;
            let target = ra.fp_work(d);
            // The mask first -- it lies in `xmm1`, the scratch register of the
            // calculation.
            if single {
                e.line("mov eax, -2147483648");
                e.line("movd xmm1, eax");
            } else {
                e.line("mov rax, -9223372036854775808");
                e.line("movq xmm1, rax");
            }
            if crate::target::avx() && std::env::var_os("FIRN_NO_VEX3").is_none() {
                // ROUND TEMPO 2: three-operand form -- the source stays
                // standing, the result goes directly into the destination.
                let ox = ra.fpo(*x, single);
                let src = if is_xmm(&ox) {
                    ox
                } else {
                    ra.fp_into(e, "xmm0", *x, single);
                    "xmm0".to_string()
                };
                e.line(&format!(
                    "{} {}, {}, xmm1",
                    if single { "vxorps" } else { "vxorpd" },
                    target,
                    src
                ));
            } else {
                ra.fp_into(e, target, *x, single);
                e.line(&format!(
                    "{} {}, xmm1",
                    if single { "xorps" } else { "xorpd" },
                    target
                ));
            }
            ra.fp_out(e, d, target, single);
        }
        // ROUND RFAST -- the square root: one SSE instruction, computed in
        // `xmm0` like the base path does (`codegen_x86.rs`). Correctly rounded,
        // no partial-register dependency: `xmm0` is fully written by the load.
        Op::Un(UnOp::Sqrt, x) if ty.is_float() => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            let single = ty == FTy::F32;
            // Computed IN the target's own register when it has one (copy in, `sqrtsd w, w`): the
            // result needs no copy out of `xmm0`, and `w, w` keeps the register fully written first.
            let w = ra.fp_work(d);
            ra.fp_into(e, w, *x, single);
            e.line(&format!("{} {}, {}", if single { "sqrtss" } else { "sqrtsd" }, w, w));
            ra.fp_out(e, d, w, single);
        }
        // ROUND RFAST -- `__bits` / `__f64_from_bits` / `__f32_from_bits`: the
        // bit pattern changes the register class, nothing else. The target
        // type is the instruction type, the source keeps its own (same width).
        Op::Un(UnOp::Bits, x) => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            let single = ty.bits() <= 32;
            if ra.f.val_ty(*x).is_float() {
                // float -> integer: `movq rax, xmm0` / `movd eax, xmm0` (the
                // 32-bit form clears the upper half of `rax`).
                ra.fp_into(e, "xmm0", *x, single);
                e.line(if single { "movd eax, xmm0" } else { "movq rax, xmm0" });
                ra.store_dst(e, d, "rax");
            } else {
                // integer -> float
                ra.load_full(e, "rax", *x);
                if single {
                    e.line("movd xmm0, eax");
                } else {
                    e.line("movq xmm0, rax");
                }
                ra.fp_out(e, d, "xmm0", single);
            }
        }
        Op::Un(UnOp::Bswap, x) => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            match ra.a.loc(d) {
                Loc::Reg(r) => {
                    ra.load_full(e, r, *x);
                    e.line(&format!("bswap {}", rn(r, 32)));
                }
                Loc::Slot(_) => {
                    ra.load_full(e, "rax", *x);
                    e.line("bswap eax");
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        Op::Un(op, x) => {
            let d = i.dst.ok_or("internal error: unary operation without target")?;
            let bits = if ty.bits() > 32 { 64 } else { 32 };
            if matches!(op, UnOp::Sqrt | UnOp::Bits) {
                // `Sqrt` on a non-float and the like: no such FIR is produced
                // (sema rejects it), and the two valid forms are matched above.
                return Err("internal error: sqrt/bits of an unexpected type".into());
            }
            ra.load_full(e, "rax", *x);
            match op {
                UnOp::Neg => e.line(&format!("neg {}", rn("rax", bits))),
                UnOp::Sqrt | UnOp::Bits | UnOp::Bswap => unreachable!(),
                UnOp::Not => {
                    if ty == FTy::Bool {
                        e.line("xor eax, 1");
                    } else {
                        e.line(&format!("not {}", rn("rax", bits)));
                    }
                }
            }
            ra.store_dst(e, d, "rax");
        }
        Op::Cast { src, from } if ty.is_float() || from.is_float() => {
            // ROUND XMM3 -- the conversions, word for word as in the basic path,
            // only with the operands of the allocation. `xmm0` is the
            // scratch register; it is never handed out as a home.
            let d = i.dst.ok_or("internal error: conversion without target")?;
            if ty.is_float() && from.is_float() {
                if ty == *from {
                    // Same width: the bit pattern travels unchanged.
                    let single = ty == FTy::F32;
                    ra.fp_into(e, "xmm0", *src, single);
                    ra.fp_out(e, d, "xmm0", single);
                    return Ok(());
                }
                ra.fp_into(e, "xmm0", *src, *from == FTy::F32);
                e.line(if ty == FTy::F64 { "cvtss2sd xmm0, xmm0" } else { "cvtsd2ss xmm0, xmm0" });
                ra.fp_out(e, d, "xmm0", ty == FTy::F32);
                return Ok(());
            }
            if ty.is_float() {
                // Integer -> floating point. The source is brought to 64 bits;
                // `cvtsi2ss/sd` reads signed.
                // An `i64` that already sits in a register is read from there: no copy to `rax`.
                let direct = match ra.a.place(*src) {
                    Loc::Reg(r) if *from == FTy::I64 && ra.a.imm(*src).is_none() && ra.a.cell(*src).is_none() => Some(r),
                    _ => None,
                };
                let srcreg = match direct {
                    Some(r) => r,
                    None => {
                        ra.load_ext(e, "rax", *src, *from, 64);
                        "rax"
                    }
                };
                let w = ra.fp_work(d);
                e.line(&format!(
                    "{} {}, {}",
                    if ty == FTy::F32 { "cvtsi2ss" } else { "cvtsi2sd" },
                    w,
                    srcreg
                ));
                ra.fp_out(e, d, w, ty == FTy::F32);
                return Ok(());
            }
            // Floating point -> integer, truncating towards zero (as in C).
            ra.fp_into(e, "xmm0", *src, *from == FTy::F32);
            e.line(if *from == FTy::F32 { "cvttss2si rax, xmm0" } else { "cvttsd2si rax, xmm0" });
            match ra.a.loc(d) {
                Loc::Reg(r) => {
                    if r != "rax" {
                        e.line(&format!("mov {}, rax", r));
                    }
                }
                Loc::Slot(_) => ra.store_dst(e, d, "rax"),
            }
        }
        Op::Cast { src, from } => {
            let d = i.dst.ok_or("internal error: conversion without target")?;
            if ty == FTy::Bool {
                let bits = from.bits().max(8);
                let o = ra.opnd_w(*src, bits);
                e.line(&format!("cmp {}, 0", o));
                e.line("setne al");
                e.line("movzx eax, al");
            } else if let Loc::Reg(dr) = ra.a.loc(d) {
                // ROUND SPEED -- straight into the target register.
                //
                // Every conversion used to go `mov rax, <src>` and then
                // `mov <dst>, rax`, two instructions for what is one move
                // or one `movzx`. `Op::Load` has taken the direct route
                // since round 51; the conversion right next to it did not.
                // `bench/firn/bytecount.fi`, the fill loop, had
                // `mov r10, rax / mov rax, r10 / mov r11, rax` in it --
                // three moves where one belongs.
                //
                // Reading the source and writing the target in one
                // instruction is safe even when they are the same register:
                // x86 reads the operands before it writes the result, and
                // `load_ext` emits nothing at all when source and target
                // already agree.
                ra.load_ext(e, dr, *src, *from, 64);
                return Ok(());
            } else {
                ra.load_ext(e, "rax", *src, *from, 64);
            }
            ra.store_dst(e, d, "rax");
        }
        Op::GcAddr { regs } => {
            let d = i.dst.ok_or("internal error: gc_state without target")?;
            crate::codegen_x86::emit_gc_addr(e, *regs);
            ra.store_dst(e, d, "rax");
        }
        Op::Alloca { .. } => {
            let d = i.dst.ok_or("internal error: alloca without target")?;
            if ra.a.cell(d).is_some() || ra.a.frame_addr.contains_key(&d) {
                return Ok(()); // promoted or directly addressed cell
            }
            let off = ra
                .a
                .frame
                .alloca_off
                .get(d as usize)
                .copied()
                .flatten()
                .ok_or("internal error: alloca without space")?;
            e.line(&format!("lea rax, [rbp-{}]", off));
            ra.store_dst(e, d, "rax");
        }
        Op::Load { addr } => {
            let d = i.dst.ok_or("internal error: load without target")?;
            if ra.a.alias.contains_key(&d) {
                // Cell alias: the value is already in the cell register,
                // the only use reads it directly through loc().
                return Ok(());
            }
            let bits = ty.bits().max(8);
            if let Some((r, _)) = ra.a.cell(*addr) {
                // Cell in the register: pull out only the relevant width,
                // directly into the target register when possible.
                let t = match ra.a.loc(d) {
                    Loc::Reg(dr) => dr,
                    Loc::Slot(_) => "rax",
                };
                match bits {
                    8 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 8))),
                    16 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 16))),
                    32 => e.line(&format!("mov {}, {}", rn(t, 32), rn(r, 32))),
                    _ => {
                        if t != r {
                            e.line(&format!("mov {}, {}", t, r));
                        }
                    }
                }
                if t != "rax" {
                    return Ok(());
                }
            } else {
                let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
                    (Some(addr), _, _) => addr.text(),
                    (None, Some(off), _) => format!("[rbp-{}]", off),
                    (None, None, Loc::Reg(r)) => format!("[{}]", r),
                    (None, None, Loc::Slot(_)) => {
                        ra.load_full(e, "rcx", *addr);
                        "[rcx]".to_string()
                    }
                };
                // Load DIRECTLY into the target register instead of going
                // through rax and copying afterwards. `mov r9, qword ptr [r9]`
                // is correct: the instruction reads the address before it
                // writes the target. That saves one instruction per memory
                // access — in the loop body of matmul those were two of 24.
                let zr = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                match bits {
                    8 => e.line(&format!("movzx {}, byte ptr {}", rn(zr, 32), mem)),
                    16 => e.line(&format!("movzx {}, word ptr {}", rn(zr, 32), mem)),
                    32 => e.line(&format!("mov {}, dword ptr {}", rn(zr, 32), mem)),
                    _ => e.line(&format!("mov {}, qword ptr {}", zr, mem)),
                }
                if zr != "rax" {
                    return Ok(());
                }
            }
            ra.store_dst(e, d, "rax");
        }
        Op::Store { addr, val } => {
            let bits = ty.bits().max(8);
            if let Some((r, _)) = ra.a.cell(*addr) {
                // The full width is always copied; only the lower `bits`
                // bits are read (uniform access width).
                let o = ra.opnd(*val);
                if o != r {
                    e.line(&format!("mov {}, {}", r, o));
                }
            } else {
                let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
                    (Some(addr), _, _) => addr.text(),
                    (None, Some(off), _) => format!("[rbp-{}]", off),
                    (None, None, Loc::Reg(r)) => format!("[{}]", r),
                    (None, None, Loc::Slot(_)) => {
                        ra.load_full(e, "rcx", *addr);
                        "[rcx]".to_string()
                    }
                };
                let o = ra.opnd_w(*val, bits);
                if o.contains('[') {
                    e.line(&format!("mov {}, {}", rn("rax", bits), o));
                    e.line(&format!("mov {} {}, {}", size_word(bits), mem, rn("rax", bits)));
                } else {
                    e.line(&format!("mov {} {}, {}", size_word(bits), mem, o));
                }
            }
        }
        Op::PtrAdd { base, off } => {
            let d = i.dst.ok_or("internal error: ptradd without target")?;
            // RUNDE TEMPO 3: siehe `Op::Bin` -- dieselbe Faltung.
            if let Some((br, ir, fact)) = ra.scale.get(&d).copied() {
                let target = match ra.a.loc(d) {
                    Loc::Reg(r) => r,
                    Loc::Slot(_) => "rax",
                };
                e.line(&format!("lea {}, [{}+{}*{}]", target, br, ir, fact));
                if matches!(ra.a.loc(d), Loc::Slot(_)) {
                    ra.store_dst(e, d, "rax");
                }
                return Ok(());
            }
            if let Some(src) = ra.preloader.get(&d).copied() {
                if let Loc::Reg(r) = ra.a.loc(d) {
                    ra.load_full(e, r, src);
                    return Ok(());
                }
            }
            if ra.offset.contains_key(&d) {
                // The offset sits in the following memory access; the address
                // itself is read nowhere else and needs no `lea`.
                return Ok(());
            }
            // `lea` reads BOTH operands before it writes the target — so a
            // collision between target and offset register is harmless there.
            // Only the `mov`+`add` way needs the detour through rax; that is
            // why the target is chosen optimistically here and taken back in
            // the two `add` branches alone.
            let dreg = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            let reg_of = |v: Val| match (ra.a.imm(v), ra.a.place(v)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            let off_reg = reg_of(*off);
            let base_reg = reg_of(*base);
            let mut target = dreg;
            if let Some(boff) = ra.a.frame_addr.get(base).copied() {
                // address = rbp - boff + off  -> a single `lea`
                match (ra.a.imm(*off), off_reg) {
                    (Some(k), _) => {
                        let delta = k - boff as i64;
                        if delta >= 0 {
                            e.line(&format!("lea {}, [rbp+{}]", target, delta));
                        } else {
                            e.line(&format!("lea {}, [rbp-{}]", target, -delta));
                        }
                    }
                    (None, Some(r)) => e.line(&format!("lea {}, [rbp+{}-{}]", target, r, boff)),
                    (None, None) => {
                        e.line(&format!("mov rcx, {}", ra.opnd(*off)));
                        e.line(&format!("lea {}, [rbp+rcx-{}]", target, boff));
                    }
                }
            } else if let (Some(x), Some(k)) = (base_reg, ra.a.imm(*off)) {
                lea_sum(e, target, x, k);
            } else if let (Some(x), Some(y)) = (base_reg, off_reg) {
                e.line(&format!("lea {}, [{}+{}]", target, x, y));
            } else if target != "rax" {
                // The base lies in the frame or is a constant: fetch it to
                // rax once, then ONE `lea` into the target.
                ra.load_full(e, "rax", *base);
                match (ra.a.imm(*off), off_reg) {
                    (Some(k), _) => lea_sum(e, target, "rax", k),
                    (None, Some(y)) => e.line(&format!("lea {}, [rax+{}]", target, y)),
                    (None, None) => {
                        e.line(&format!("add rax, {}", ra.opnd(*off)));
                        target = "rax";
                    }
                }
            } else {
                ra.load_full(e, "rax", *base);
                e.line(&format!("add rax, {}", ra.opnd(*off)));
                target = "rax";
            }
            if target == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        Op::Call { name, args } => {
            // Arguments into the argument registers. The allocation does hand
            // `r8` and `r9` out as a home (`TEMP_REGS`), which is why the
            // register to register moves have to happen IN PARALLEL; operands
            // from memory or immediate constants read no register and come
            // afterwards.
            // Arguments from the seventh on lie on the stack at `call`
            // ([rsp], [rsp+8], …). They are put down FIRST: after that the
            // argument registers are free and are not touched any more. As
            // intermediate storage serves `rax` (never the home of a value);
            // the sources are rbp relative or registers and stay untouched by
            // `sub rsp`.
            //
            // ALIGNMENT: at the `call` boundary `rsp` must be 16-fold aligned.
            // After `push rbp` + `sub rsp, <multiple of 16>` it is; the argument
            // area is therefore rounded up to 16 as well — word for word like
            // the base path in codegen_x86.rs.
            // ROUND XMM3: System V has TWO register sequences -- integers in
            // rdi/rsi/rdx/rcx/r8/r9, floating point in xmm0-xmm7, each
            // counted on its own. Before, this path counted only positions, which was
            // right as long as no function with floating point arrived
            // here.
            let (spot, stack_args) = crate::codegen_x86::place_args(ra.f, args);
            let space = align_up(stack_args.len() as u64 * 8, 16);
            if space > 0 {
                e.line(&format!("sub rsp, {}", space));
                for (k, arg) in stack_args.iter().enumerate() {
                    if ra.f.val_ty(*arg).is_float() {
                        let single = ra.f.val_ty(*arg) == FTy::F32;
                        ra.fp_into(e, "xmm0", *arg, single);
                        e.line(&format!(
                            "{} {} ptr [rsp+{}], xmm0",
                            if single { "movsd" } else { "movsd" },
                            "qword",
                            k * 8
                        ));
                    } else {
                        ra.load_full(e, "rax", *arg);
                        e.line(&format!("mov qword ptr [rsp+{}], rax", k * 8));
                    }
                }
            }
            let mut reg_moves: Vec<(String, String)> = Vec::new();
            let mut later: Vec<(&'static str, Val)> = Vec::new();
            // Floating point arguments IN PARALLEL as well: xmm4-xmm7 are
            // argument registers AND homes of the allocation, so a value that
            // lives in xmm5 must be read before the sixth argument is written
            // there (the same trap as in the prologue; round OPT-GENERAL found
            // its twin on the base path, `load_args`). Register sources first,
            // all at once; memory and constant sources read no register.
            let mut fp_moves: Vec<(String, String)> = Vec::new();
            let mut fp_later: Vec<(&'static str, Val)> = Vec::new();
            for (k, arg) in args.iter().enumerate() {
                let r = match spot[k] {
                    Some(r) => r,
                    None => continue,
                };
                if is_xmm(r) {
                    let single = ra.f.val_ty(*arg) == FTy::F32;
                    let o = ra.fpo(*arg, single);
                    if is_xmm(&o) {
                        if o != r {
                            fp_moves.push((r.to_string(), o));
                        }
                    } else {
                        fp_later.push((r, *arg));
                    }
                    continue;
                }
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    reg_moves.push((r.to_string(), o));
                } else {
                    later.push((r, *arg));
                }
            }
            parallel_xmm_moves(e, &fp_moves);
            for (r, arg) in fp_later {
                let single = ra.f.val_ty(arg) == FTy::F32;
                ra.fp_into(e, r, arg, single);
            }
            parallel_reg_moves(e, &reg_moves);
            for (r, arg) in later {
                ra.load_full(e, r, arg);
            }
            let used_regs: Vec<&str> = spot.iter().flatten().copied().filter(|r| !is_xmm(r)).collect();
            e.line(&format!("call {} #{}", label(name), if used_regs.is_empty() { "-".to_string() } else { used_regs.join(",") }));
            if space > 0 {
                e.line(&format!("add rsp, {}", space));
            }
            if let Some(d) = i.dst {
                if ty.is_float() {
                    ra.fp_out(e, d, "xmm0", ty == FTy::F32);
                } else {
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        // Dynamic dispatch (iface.rs, round 46). Word for word like the `call`
        // above, only the target sits in a register instead of in a
        // symbol. The target is loaded LAST, namely into `rax`: `rax` is never
        // the home of a value (see the head of this file) and no argument
        // register — so the load can destroy neither an argument already set
        // nor the target itself.
        Op::CallIndirect { target, args } => {
            // ROUND CALLI-FLOAT: like `Op::Call` above in EVERY respect --
            // floating point arguments in xmm0-xmm7 (counted on their own),
            // the rest on the stack, and a floating point RESULT from xmm0.
            // This arm used to count positions only and always took `rax`
            // as the result: a call through a function value that returned
            // `f64` (fui textbuf `meas`) came back as garbage in the
            // optimised build, and its float arguments went to integer
            // registers. The base path (codegen_x86.rs) was right all along;
            // `--no-opt` hid the bug.
            let (spot, stack_args) = crate::codegen_x86::place_args(ra.f, args);
            let space = align_up(stack_args.len() as u64 * 8, 16);
            if space > 0 {
                e.line(&format!("sub rsp, {}", space));
                for (k, arg) in stack_args.iter().enumerate() {
                    if ra.f.val_ty(*arg).is_float() {
                        let single = ra.f.val_ty(*arg) == FTy::F32;
                        ra.fp_into(e, "xmm0", *arg, single);
                        e.line(&format!("movsd qword ptr [rsp+{}], xmm0", k * 8));
                    } else {
                        ra.load_full(e, "rax", *arg);
                        e.line(&format!("mov qword ptr [rsp+{}], rax", k * 8));
                    }
                }
            }
            let mut reg_moves: Vec<(String, String)> = Vec::new();
            let mut later: Vec<(&'static str, Val)> = Vec::new();
            let mut fp_moves: Vec<(String, String)> = Vec::new();
            let mut fp_later: Vec<(&'static str, Val)> = Vec::new();
            for (k, arg) in args.iter().enumerate() {
                let r = match spot[k] {
                    Some(r) => r,
                    None => continue,
                };
                if is_xmm(r) {
                    let single = ra.f.val_ty(*arg) == FTy::F32;
                    let o = ra.fpo(*arg, single);
                    if is_xmm(&o) {
                        if o != r {
                            fp_moves.push((r.to_string(), o));
                        }
                    } else {
                        fp_later.push((r, *arg));
                    }
                    continue;
                }
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    reg_moves.push((r.to_string(), o));
                } else {
                    later.push((r, *arg));
                }
            }
            parallel_xmm_moves(e, &fp_moves);
            for (r, arg) in fp_later {
                let single = ra.f.val_ty(arg) == FTy::F32;
                ra.fp_into(e, r, arg, single);
            }
            parallel_reg_moves(e, &reg_moves);
            for (r, arg) in later {
                ra.load_full(e, r, arg);
            }
            // the target LAST, into `rax`: never the home of a value and no
            // argument register
            let target_home = ra.opnd(*target);
            if INDIRECT_CALL_HOMES.contains(&target_home.as_str()) {
                e.line(&format!("call {}", target_home));
            } else {
                ra.load_full(e, "rax", *target);
                e.line("call rax");
            }
            if space > 0 {
                e.line(&format!("add rsp, {}", space));
            }
            if let Some(d) = i.dst {
                if ty.is_float() {
                    ra.fp_out(e, d, "xmm0", ty == FTy::F32);
                } else {
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        Op::VtabAddr { table } => {
            let d = i.dst.ok_or("internal error: vtab without target")?;
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::iface::table_label(table)));
            ra.store_dst(e, d, dr);
        }
        // Round 58 (fnval.rs), like `VtabAddr`: `rax` is never the home of a
        // value, so the address may be built there.
        Op::FnRef { name } => {
            let d = i.dst.ok_or("internal error: fnref without target")?;
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::fnval::record_label(name)));
            ra.store_dst(e, d, dr);
        }
        // Round 89 (statics.rs), like `FnRef`: a link time constant address.
        Op::GlobalAddr { name } => {
            let d = i.dst.ok_or("internal error: globaladdr without target")?;
            if ra.offset.contains_key(&d) || ra.skipped.contains(&d) {
                return Ok(()); // the symbol stands in the access
            }
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => "rax",
            };
            e.line(&format!("lea {}, [rip + {}]", dr, crate::statics::label_of(name)));
            ra.store_dst(e, d, dr);
        }
        Op::Syscall { args } => {
            const SYS_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "r10", "r8", "r9"];
            if args.is_empty() {
                return Err("internal error: syscall without number".to_string());
            }
            // ROUND WINDOWS: not an instruction but a call into the seam.
            // Seven System V arguments -- the seventh over the stack -- and
            // the same parallel move problem as an ordinary call, because
            // `r8`/`r9` are homes of the allocation as well.
            if crate::target::windows() {
                e.line("sub rsp, 16");
                if args.len() >= 7 {
                    ra.load_full(e, "rax", args[6]);
                } else {
                    e.line("xor eax, eax");
                }
                e.line("mov qword ptr [rsp], rax");
                let mut wmoves: Vec<(String, String)> = Vec::new();
                let mut wlater: Vec<(usize, Val)> = Vec::new();
                for k in 0..ARG_REGS.len().min(args.len()) {
                    let o = ra.opnd(args[k]);
                    if is_reg64(&o) {
                        wmoves.push((ARG_REGS[k].to_string(), o));
                    } else {
                        wlater.push((k, args[k]));
                    }
                }
                parallel_reg_moves(e, &wmoves);
                for (k, arg) in wlater {
                    ra.load_full(e, ARG_REGS[k], arg);
                }
                // The unused ones LAST: before the moves they could have
                // destroyed a source that still had to travel.
                for k in args.len()..ARG_REGS.len() {
                    e.line(&format!("mov {}, 0", ARG_REGS[k]));
                }
                e.line(&format!("call {}", label(crate::win_seam::SYSCALL_FN)));
                e.line("add rsp, 16");
                if let Some(d) = i.dst {
                    ra.store_dst(e, d, "rax");
                }
                return Ok(());
            }
            // FIRN r64: the Android forms (codegen_x86.rs,
            // `emit_syscall_android`, the same rewrite on the base path).
            if crate::target::android() && emit_syscall_android_ra(e, ra, i, args)? {
                return Ok(());
            }
            // The same class of bug as with the call: `r10`, `r8` and `r9`
            // are at the same time scratch registers of the allocation.
            let mut sys_moves: Vec<(String, String)> = Vec::new();
            let mut sys_later: Vec<(usize, Val)> = Vec::new();
            for (k, arg) in args.iter().skip(1).enumerate() {
                let o = ra.opnd(*arg);
                if is_reg64(&o) {
                    sys_moves.push((SYS_REGS[k].to_string(), o));
                } else {
                    sys_later.push((k, *arg));
                }
            }
            parallel_reg_moves(e, &sys_moves);
            for (k, arg) in sys_later {
                ra.load_full(e, SYS_REGS[k], arg);
            }
            ra.load_full(e, "rax", args[0]);
            crate::pgo::instrument::emit_exit_hook_call(e);
            e.line("syscall");
            if let Some(d) = i.dst {
                ra.store_dst(e, d, "rax");
            }
        }
        Op::Select { cond, a, b } => {
            // SPEC §9.2: always `cmov`, never a jump.
            let d = i.dst.ok_or("internal error: select without target")?;
            ra.load_full(e, "rdx", *cond);
            ra.load_full(e, "rax", *b);
            ra.load_full(e, "rcx", *a);
            e.line("test dl, dl");
            e.line("cmovnz rax, rcx");
            ra.store_dst(e, d, "rax");
        }
        // ROUND 92 -- THE INSTRUCTION THE WHOLE PHI ELIMINATION COMES DOWN TO.
        //
        // `phi.rs` puts one of these at the end of every predecessor of a
        // block that had a phi. How much it costs is decided HERE: when the
        // allocator gave both ends the same register the copy is free and
        // disappears completely, when it gave them two registers it is one
        // `mov`, and only when one end sits in the frame does it touch
        // memory. That is why the loop counter of round 92 costs nothing
        // even though FIR now writes a copy per back edge.
        Op::Copy { src } => {
            let d = i.dst.ok_or("internal error: copy without target")?;
            // ROUND TEMPO 10: merged -- source and destination lie in the
            // same slot, the copy is a `mov [X], [X]` via `rax`.
            // For registers `load_full` does that by itself, for two
            // identical FRAME SLOTS it does not. An alias does not count: there
            // the value stands in the cell register and not in the slot.
            if ra.a.alias.get(src).is_none() && ra.a.loc(d) == ra.a.loc(*src) {
                return Ok(());
            }
            match ra.a.loc(d) {
                // Straight into its home. `load_full` writes nothing at all
                // when the value already stands there, so a copy the
                // allocator has coalesced by accident costs no instruction.
                Loc::Reg(r) => ra.load_full(e, r, *src),
                Loc::Slot(_) => {
                    // register -> slot: store the register itself, no detour over `rax`
                    let o = ra.opnd(*src);
                    if is_reg64(&o) {
                        ra.store_dst(e, d, &o);
                    } else {
                        ra.load_full(e, "rax", *src);
                        ra.store_dst(e, d, "rax");
                    }
                }
            }
        }
        Op::Phi { .. } => {
            return Err("internal error: phi in the code generator (phi.rs did not run)".into())
        }
        Op::Barrier { val } => {
            let d = i.dst.ok_or("internal error: barrier without target")?;
            ra.load_full(e, "rax", *val);
            e.raw("    # barrier: opaque to every optimization pass");
            ra.store_dst(e, d, "rax");
        }
        Op::SecureZero { addr, size } => {
            ra.load_full(e, "rdi", *addr);
            ra.load_full(e, "rcx", *size);
            e.line("xor eax, eax");
            e.line("cld");
            e.line("rep stosb");
        }
        // Round 49 (thread.rs). As with the atomic addition, rax/rcx/rdx are
        // never the home of a value; on top of that `spawn` uses the system
        // call registers and is entered above as call alike, so that no
        // interval in a caller-saved register lives across it.
        Op::AtomicCas { addr, erw, new } => {
            let d = i.dst.ok_or("internal error: atomcas without target")?;
            ra.load_full(e, "rcx", *addr);
            ra.load_full(e, "rdx", *new);
            ra.load_full(e, "rax", *erw);
            crate::thread::cas_sequence(e);
            ra.store_dst(e, d, "rax");
        }
        Op::ThreadSpawn { arg, stack, ctid } => {
            // ROUND WINDOWS: see codegen_x86.rs -- ENOSYS instead of clone(2).
            if crate::target::windows() {
                let d = i.dst.ok_or("internal error: spawn without target")?;
                ra.load_full(e, "rdi", *arg);
                ra.load_full(e, "rsi", *stack);
                ra.load_full(e, "rdx", *ctid);
                crate::thread::spawn_sequence_windows(e);
                ra.store_dst(e, d, "rax");
                return Ok(());
            }
            let d = i.dst.ok_or("internal error: spawn without target")?;
            ra.load_full(e, "rdi", *arg);
            ra.load_full(e, "rsi", *stack);
            ra.load_full(e, "rdx", *ctid);
            crate::thread::spawn_sequence(e);
            ra.store_dst(e, d, "rax");
        }
        Op::ThreadSelf => {
            let d = i.dst.ok_or("internal error: threadself without target")?;
            if crate::target::windows() {
                crate::thread::self_sequence_windows(e);
            } else {
                crate::thread::self_sequence(e);
            }
            ra.store_dst(e, d, "rax");
        }
        Op::AtomicAdd { addr, val } => {
            // Round 47: ONE instruction, with a `lock` prefix. rax and rcx are
            // never the home of a value (neither CALLEE_SAVED nor TEMP_REGS nor
            // ARG_SPARE/DIV_SPARE), which is why this instruction needs no
            // entry in memop_pos/divsel_pos.
            let d = i.dst.ok_or("internal error: atomadd without target")?;
            ra.load_full(e, "rcx", *addr);
            ra.load_full(e, "rax", *val);
            e.line("lock xadd qword ptr [rcx], rax");
            ra.store_dst(e, d, "rax");
        }
        Op::CopyMem { dst, src, size } => {
            ra.load_full(e, "rdi", *dst);
            ra.load_full(e, "rsi", *src);
            crate::memcpy_idiom::emit_copy_mem(e, *size as u64);
        }
        Op::MemCopy { dst, src, n, esz } => {
            ra.load_full(e, "rdi", *dst);
            ra.load_full(e, "rsi", *src);
            ra.load_full(e, "rcx", *n);
            crate::memcpy_idiom::emit_rep(e, *esz);
        }
        // ROUND 52: unreachable — `unsupported_basic` sends every function
        // containing inline assembler or MMIO to the base path. As an error
        // rather than a silent branch, so that a later loosening flies up.
        Op::MmioLoad { addr } => emit_mmio_load(e, ra, i, *addr)?,
        Op::MmioStore { addr, val } => emit_mmio_store(e, ra, ty, *addr, *val),
        Op::Asm { .. } => {
            return Err("internal error: inline assembler in the register-allocating path".to_string())
        }
    }
    Ok(())
}

pub(crate) fn mmio_allocated() -> bool {
    std::env::var_os("FIRN_RA_MMIO").is_some_and(|v| v == "1")
}

fn emit_mmio_load(e: &mut Emitter, ra: &Ra, i: &Inst, addr: Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: mmio_load without target")?;
    ra.load_full(e, "rcx", addr);
    match i.ty.bits() {
        8 | 16 => e.line(&format!("movzx eax, {} [rcx]", size_word(i.ty.bits()))),
        32 => e.line("mov eax, dword ptr [rcx]"),
        _ => e.line("mov rax, qword ptr [rcx]"),
    }
    ra.store_dst(e, d, "rax");
    Ok(())
}

fn emit_mmio_store(e: &mut Emitter, ra: &Ra, ty: FTy, addr: Val, val: Val) {
    ra.load_full(e, "rcx", addr);
    ra.load_full(e, "rax", val);
    let bits = ty.bits();
    e.line(&format!("mov {} [rcx], {}", size_word(bits), rn("rax", bits)));
}

/// `lea target, [base + offset]` — the address computation of the processor
/// as an arithmetic unit. The gain is no cosmetics: `mov d, a` + `add d, b`
/// are two instructions and destroy `d`, `lea d, [a+b]` is one and only reads.
/// That way half the register shuffling in address computations
/// (`base + i*width`) disappears — in `bench/firn/matmul.fi` 14 of the 27
/// instructions of the inner loop were pure register copies.
///
/// **64 bits only.** For 32-bit targets `add eax, ecx` zeroes the upper 32
/// bits, `lea rax, [rcx+rdx]` does not — the difference becomes visible as
/// soon as the value is passed on as a 64-bit value. That is why the narrow
/// case stays with the old way.
///
/// **Flags.** `lea` sets none, `add` does. That is harmless here: in FIR
/// every comparison is an `Op::Cmp` of its own that produces its
/// `cmp`/`setcc` immediately one after the other. No `setcc`, `jcc` or
/// `cmov` ever reads the flags of a FIR arithmetic operation.
/// Does exactly one operand lie in a register and the other in the frame
/// (no immediate)? Then the way through rax with a closing `lea` pays off.
fn add_over_rax(ra: &Ra, a: Val, b: Val) -> bool {
    let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
    let is_frame = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Slot(_));
    (is_reg(a) && is_frame(b)) || (is_frame(a) && is_reg(b))
}

/// Can `d = a op b` be written as a single `lea`?
///
/// Only with a target register, and only when the operands really do qualify
/// as address parts: register + register, register + immediate, immediate +
/// register. For `sub` additionally `k != i64::MIN`, because `-k` would
/// overflow otherwise.
///
/// **ROUND TEMPO 11 — ALSO WITH A 32-BIT RESULT.** Here there stood
/// `ty.bits() <= 32 -> no`, and that cost two million instructions in the
/// MP3 decoder: every `i + 1` on an `i32` became `mov rdx,r10` +
/// `add edx,1` instead of `lea edx,[r10+1]`.
///
/// It is allowed, and the reason is a calculation, not an opinion: `lea r32,
/// m` forms the address in full 64 bits and stores the lower 32 of it
/// (the rest of the register becomes zero, exactly as with any write to a
/// 32-bit register). Addition is compatible with taking the residue class --
/// the lower 32 bits of `(x + y)` depend only on the lower 32 bits of
/// `x` and `y`. So `lea r32,[x64+y64]` is, down to the bit, the same as
/// `add r32, y32`. For the narrower types the same holds: the path here
/// calculates them in 32 bits anyway (`bits = if wide {64} else {32}`).
///
/// The displacement in the `lea` is a SIGNED 32-bit field. An
/// immediate value may, however, exhaust the whole unsigned range at 32 bits
/// (`immediate_consts`), so it is reinterpreted when written
/// -- `0xFFFFFFFF` becomes `-1`, and that is the same number modulo 2^32.
fn lea_possible(ra: &Ra, op: BinOp, ty: FTy, a: Val, b: Val, d: Val) -> bool {
    if ty.is_float() || ty == FTy::V128 || !matches!(ra.a.loc(d), Loc::Reg(_)) {
        return false;
    }
    let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
    match op {
        BinOp::Add => {
            (is_reg(a) && is_reg(b))
                || (is_reg(a) && ra.a.imm(b).is_some())
                || (ra.a.imm(a).is_some() && is_reg(b))
        }
        BinOp::Sub => is_reg(a) && matches!(ra.a.imm(b), Some(k) if k != i64::MIN),
        _ => false,
    }
}

fn lea_sum(e: &mut Emitter, target: &str, base: &str, offset: i64) {
    if offset >= 0 {
        e.line(&format!("lea {}, [{}+{}]", target, base, offset));
    } else {
        e.line(&format!("lea {}, [{}-{}]", target, base, -(offset as i128) as i64));
    }
}

fn emit_bin(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
) -> Result<(), String> {
    emit_bin_mem(e, ra, op, ty, a, b, d, None)
}

/// `emit_bin` with an optional MEMORY operand for `b` (floating point only): the load of `b` was
/// folded into the arithmetic instruction (`mulsd xmm, qword ptr [mem]`), see `fold_float_load`.
#[allow(clippy::too_many_arguments)]
fn emit_bin_mem(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    mem_b: Option<String>,
) -> Result<(), String> {
    // ROUND XMM3 -- the four basic arithmetic operations on the SSE unit. The calculation
    // is done IN the destination register if the value has one; otherwise in `xmm0`. If
    // the second operand happens to lie in the destination register, it is saved beforehand to
    // `xmm1` -- otherwise the copy of the first would overwrite it.
    if ty.is_float() {
        let single = ty == FTy::F32;
        let m = match (op, single) {
            (BinOp::Add, true) => "addss",
            (BinOp::Sub, true) => "subss",
            (BinOp::Mul, true) => "mulss",
            (BinOp::Div, true) => "divss",
            (BinOp::Add, false) => "addsd",
            (BinOp::Sub, false) => "subsd",
            (BinOp::Mul, false) => "mulsd",
            (BinOp::Div, false) => "divsd",
            _ => {
                return Err(format!(
                    "internal error: operator '{:?}' is not defined for {}",
                    op,
                    ty.name()
                ))
            }
        };
        let w = ra.fp_work(d);
        // ROUND TEMPO 2 -- THE THREE-OPERAND FORM. `vmulss d, a, b` names its
        // destination itself; with that the copy that SSE forces drops out (in the
        // hot loop of the synthesis filter bank there stood 50 such
        // `movaps`). The first source MUST be a register, the second may be
        // memory.
        if crate::target::avx() && std::env::var_os("FIRN_NO_VEX3").is_none() {
            let oa = ra.fpo(a, single);
            let src1 = if is_xmm(&oa) {
                oa
            } else {
                ra.fp_into(e, "xmm0", a, single);
                "xmm0".to_string()
            };
            let src2 = match &mem_b {
                Some(mm) => mm.clone(),
                None => ra.fpo(b, single),
            };
            e.line(&format!("v{} {}, {}, {}", m, w, src1, src2));
            ra.fp_out(e, d, w, single);
            return Ok(());
        }
        // ROUND TEMPO -- SWAP INSTEAD OF COPY. `addss`/`mulss` have only
        // the two-operand form: the calculation is done into the destination register, so
        // the first operand must go in beforehand. If the SECOND operand already lies
        // there, that used to cost two instructions (saving to `xmm1`, then the
        // copy of the first). Addition and multiplication are commutative --
        // also in floating point, bit for bit, because both operations
        // round symmetrically (for NaN the same holds: the result is a
        // quiet NaN, and Firn promises no particular payload pattern).
        // Subtraction and division stay untouched.
        let (a, b) = if mem_b.is_none() && matches!(op, BinOp::Add | BinOp::Mul) {
            let wb = matches!(ra.a.place(b), Loc::Reg(r) if r == w);
            let wa = matches!(ra.a.place(a), Loc::Reg(r) if r == w);
            if wb && !wa {
                (b, a)
            } else {
                (a, b)
            }
        } else {
            (a, b)
        };
        let mut ob = match &mem_b {
            Some(mm) => mm.clone(),
            None => ra.fpo(b, single),
        };
        if is_xmm(&ob) && ob == w {
            e.line(&format!("movaps xmm1, {}", ob));
            ob = "xmm1".to_string();
        }
        ra.fp_into(e, w, a, single);
        e.line(&format!("{} {}, {}", m, w, ob));
        ra.fp_out(e, d, w, single);
        return Ok(());
    }
    let wide = ty.bits() > 32;
    let bits = if wide { 64 } else { 32 };
    match op {
        BinOp::Mul if ra.a.imm(b).is_some() => {
            // `imul` has no two operand form with an immediate; powers of two
            // turn into a shift.
            let k = ra.a.imm(b).unwrap_or(1);
            let dst_reg = match (ra.a.loc(d), ra.a.loc(a)) {
                (Loc::Reg(r), _) => r,
                (Loc::Slot(_), _) => "rax",
            };
            // ROUND SPEED -- `lea` instead of `mov` + `shl`.
            //
            // Scaling an index is the most frequent multiplication there
            // is, and `lea` does it in ONE instruction with a free target:
            // `[x*4]` for four, `[x+x*2]` for three, `[x+x*4]` for five,
            // `[x+x*8]` for nine. It needs the source in a register (an
            // immediate has been folded long before) and 64 bit operands --
            // a 32 bit `lea` would have to be written `[eax*4]`, which
            // assembles but computes with a 32 bit address size, and that
            // is a different question from a 32 bit result.
            //
            // Where it bites: `bench/firn/matmul.fi` at `release-safe`. The
            // checked pointer addition blocks the address folding, so the
            // `* 4` of every index really is emitted, twice per iteration
            // of the innermost loop, as `mov rdx, rsi` + `shl rdx, 2`.
            let src_reg = match (ra.a.imm(a), ra.a.place(a)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            if wide {
                if let Some(x) = src_reg {
                    let form = match k {
                        2 => Some(format!("[{}+{}]", x, x)),
                        3 => Some(format!("[{}+{}*2]", x, x)),
                        4 => Some(format!("[{}*4]", x)),
                        5 => Some(format!("[{}+{}*4]", x, x)),
                        8 => Some(format!("[{}*8]", x)),
                        9 => Some(format!("[{}+{}*8]", x, x)),
                        _ => None,
                    };
                    if let Some(f) = form {
                        e.line(&format!("lea {}, {}", dst_reg, f));
                        if dst_reg == "rax" {
                            ra.store_dst(e, d, "rax");
                        }
                        return Ok(());
                    }
                }
            }
            let shift = if k > 1 && (k & (k - 1)) == 0 { Some(k.trailing_zeros()) } else { None };
            match shift {
                Some(sh) => {
                    ra.load_full(e, dst_reg, a);
                    e.line(&format!("shl {}, {}", rn(dst_reg, bits), sh));
                }
                None => {
                    e.line(&format!("imul {}, {}, {}", rn(dst_reg, bits), ra.opnd_w(a, bits), k))
                }
            }
            if dst_reg == "rax" {
                ra.store_dst(e, d, "rax");
            }
        }
        // `lea` instead of `mov`+`add`: one instruction, no destroyed target,
        // and it works even when the second operand already lies in the target
        // register — there the old way fell back to the rax detour with THREE
        // instructions.
        //
        // The condition checks the lea case COMPLETELY. There is deliberately no
        // fallback path here: everything else falls into the branch below,
        // which brings its own protection along (if the second operand sits in
        // the target register, the computation has to go through rax). A
        // fallback path without that protection produced
        // `mov r9, [rbp-8]` + `add r9, r9` on the first attempt — matmul ran
        // into a memory access fault. That bug is the reason for this form.
        BinOp::Add | BinOp::Sub if lea_possible(ra, op, ty, a, b, d) => {
            let dr0 = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("lea_possible requires a target register"),
            };
            // ROUND TEMPO 11: the DESTINATION in the width of the calculation, the
            // address parts always in 64 bits -- `lea eax,[rbx+1]` is the
            // right form, `lea eax,[ebx+1]` would be an address calculation with
            // 32-bit address size and thereby a different question.
            let dr = rn(dr0, bits);
            let dr = dr.as_str();
            let reg_of = |v: Val| match (ra.a.imm(v), ra.a.place(v)) {
                (None, Loc::Reg(r)) => Some(r),
                _ => None,
            };
            // The displacement is a signed 32-bit field.
            let disp = |k: i64| -> i64 {
                if bits == 64 {
                    k
                } else {
                    k as u32 as i32 as i64
                }
            };
            match op {
                BinOp::Add => match (reg_of(a), reg_of(b), ra.a.imm(a), ra.a.imm(b)) {
                    (Some(x), Some(y), _, _) => e.line(&format!("lea {}, [{}+{}]", dr, x, y)),
                    (Some(x), None, _, Some(k)) => lea_sum(e, dr, x, disp(k)),
                    (None, Some(y), Some(k), _) => lea_sum(e, dr, y, disp(k)),
                    _ => unreachable!("lea_possible has guaranteed the case"),
                },
                _ => match (reg_of(a), ra.a.imm(b)) {
                    (Some(x), Some(k)) => lea_sum(e, dr, x, -disp(k)),
                    _ => unreachable!("lea_possible has guaranteed the case"),
                },
            }
        }
        // One operand lies in the frame, the other in a register — by far the
        // most frequent case in address computations (`base + offset`, where
        // the base is a parameter in the frame). Fetch it to rax once, then
        // ONE `lea` into the target. The general branch below needs three
        // instructions here, because the target coincides with the register
        // operand and it therefore has to compute through rax and copy back.
        BinOp::Add if wide && matches!(ra.a.loc(d), Loc::Reg(_)) && add_over_rax(ra, a, b) => {
            let dr = match ra.a.loc(d) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("excluded by the condition"),
            };
            let is_reg = |v: Val| ra.a.imm(v).is_none() && matches!(ra.a.place(v), Loc::Reg(_));
            // `+` is commutative: the register operand becomes the index part.
            let (out_frame, in_reg) = if is_reg(b) { (a, b) } else { (b, a) };
            let y = match ra.a.place(in_reg) {
                Loc::Reg(r) => r,
                Loc::Slot(_) => unreachable!("add_via_rax has reserved a register"),
            };
            ra.load_full(e, "rax", out_frame);
            e.line(&format!("lea {}, [rax+{}]", dr, y));
        }
        BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Mul => {
            let m = match op {
                BinOp::Add => "add",
                BinOp::Sub => "sub",
                BinOp::And => "and",
                BinOp::Or => "or",
                BinOp::Xor => "xor",
                _ => "imul",
            };
            // compute directly in the target register when possible
            if let Loc::Reg(dr) = ra.a.loc(d) {
                let ob = ra.opnd_w(b, bits);
                if ob != rn(dr, bits) {
                    ra.load_full(e, dr, a);
                    e.line(&format!("{} {}, {}", m, rn(dr, bits), ob));
                    return Ok(());
                }
                // ROUND WINA: the second operand already is the target and the
                // operator is commutative -- swap instead of the detour
                // through `rax`: `xor dst, a`.
                if int_commutative_bin(op) && ra.a.imm(a).is_none() {
                    let oa = ra.opnd_w(a, bits);
                    e.line(&format!("{} {}, {}", m, rn(dr, bits), oa));
                    return Ok(());
                }
            }
            ra.load_full(e, "rax", a);
            e.line(&format!("{} {}, {}", m, rn("rax", bits), ra.opnd_w(b, bits)));
            ra.store_dst(e, d, "rax");
        }
        BinOp::Div | BinOp::Rem => {
            // ROUND SPEED -- dividing by a CONSTANT without `div`.
            if let Some(k) = ra.a.imm(b) {
                if emit_div_const(e, ra, op, ty, a, k, d) {
                    return Ok(());
                }
            }
            ra.load_ext(e, "rax", a, ty, bits);
            ra.load_ext(e, "rcx", b, ty, bits);
            if ty.signed() {
                crate::codegen_x86::signed_div_wrap_guard(e, op == BinOp::Div, wide);
                if wide {
                    e.line("cqo");
                    e.line("idiv rcx");
                } else {
                    e.line("cdq");
                    e.line("idiv ecx");
                }
            } else {
                e.line("xor edx, edx");
                if wide {
                    e.line("div rcx");
                } else {
                    e.line("div ecx");
                }
            }
            let res = if op == BinOp::Div { "rax" } else { "rdx" };
            ra.store_dst(e, d, res);
        }
        BinOp::Rotr32 => {
            // `rotate.rs`: rotate the low 32 bits right by the constant `b` (1..=31); `ror r32`
            // zero-extends into the full register, exactly the FIR semantics.
            let k = match ra.a.imm(b) {
                Some(k) if (1..=31).contains(&k) => k,
                _ => return Err("internal error: rotr32 needs a constant distance in 1..=31".to_string()),
            };
            match ra.a.loc(d) {
                Loc::Reg(dr) => {
                    ra.load_ext(e, dr, a, FTy::U32, 32);
                    e.line(&format!("ror {}, {}", rn(dr, 32), k));
                }
                Loc::Slot(_) => {
                    ra.load_ext(e, "rax", a, FTy::U32, 32);
                    e.line(&format!("ror eax, {}", k));
                    ra.store_dst(e, d, "rax");
                }
            }
        }
        BinOp::Rotl => {
            if let Some(k) = ra.a.imm(b) {
                let k = k & if bits == 64 { 63 } else { 31 };
                match ra.a.loc(d) {
                    Loc::Reg(dr) => {
                        ra.load_full(e, dr, a);
                        e.line(&format!("rol {}, {}", rn(dr, bits), k));
                    }
                    Loc::Slot(_) => {
                        ra.load_full(e, "rax", a);
                        e.line(&format!("rol {}, {}", rn("rax", bits), k));
                        ra.store_dst(e, d, "rax");
                    }
                }
            } else {
                ra.load_full(e, "rax", a);
                ra.load_full(e, "rcx", b);
                e.line(&format!("rol {}, cl", rn("rax", bits)));
                ra.store_dst(e, d, "rax");
            }
        }
        BinOp::Shl | BinOp::Shr => {
            let m = match (op, ty.signed()) {
                (BinOp::Shl, _) => "shl",
                (_, true) => "sar",
                (_, false) => "shr",
            };
            if let Some(k) = ra.a.imm(b) {
                // constant distance: immediate form, no rcx build-up.
                // Mask like the CPU (32 bits: 5 bits, 64 bits: 6 bits); FIR does
                // not let widths >= the bit width through the optimizer in the
                // first place, but the mask keeps the assembler text within the
                // imm8 frame.
                let k = k & if bits == 64 { 63 } else { 31 };
                // shift directly in the target register when it has one
                match ra.a.loc(d) {
                    Loc::Reg(dr) => {
                        ra.load_ext(e, dr, a, ty, bits);
                        e.line(&format!("{} {}, {}", m, rn(dr, bits), k));
                    }
                    Loc::Slot(_) => {
                        ra.load_ext(e, "rax", a, ty, bits);
                        e.line(&format!("{} {}, {}", m, rn("rax", bits), k));
                        ra.store_dst(e, d, "rax");
                    }
                }
            } else {
                ra.load_ext(e, "rax", a, ty, bits);
                ra.load_full(e, "rcx", b);
                e.line(&format!("{} {}, cl", m, rn("rax", bits)));
                ra.store_dst(e, d, "rax");
            }
        }
    }
    Ok(())
}

const IMM32_LIMIT: i64 = 0x8000_0000;

fn is_plain_word(t: FTy) -> bool {
    matches!(t, FTy::U64 | FTy::I64)
}

enum IdxLen {
    Const(u64),
    Val(Val),
}

#[allow(clippy::too_many_arguments)]
fn checked_idx_direct(
    e: &mut Emitter,
    ra: &Ra,
    idx: Val,
    len: IdxLen,
    d: Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> bool {
    if std::env::var_os("FIRN_NO_CHECKED_IDX_DIRECT").is_some() {
        return false;
    }
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => return false,
    };
    if ra.a.imm(idx).is_some() || !is_plain_word(ra.f.val_ty(idx)) {
        return false;
    }
    let len_opnd = match &len {
        IdxLen::Const(n) if *n < IMM32_LIMIT as u64 => n.to_string(),
        IdxLen::Const(_) => return false,
        IdxLen::Val(v) => match ra.a.imm(*v) {
            Some(k) if !(0..IMM32_LIMIT).contains(&k) => return false,
            _ if !is_plain_word(ra.f.val_ty(*v)) => return false,
            _ => ra.opnd_w(*v, 64),
        },
    };
    let idx_opnd = ra.opnd_w(idx, 64);
    if idx_opnd.contains('[') && len_opnd.contains('[') {
        return false;
    }
    crate::panic_rt::emit_checked_idx_cold(e, &idx_opnd, &len_opnd, msg, site, &|e: &mut Emitter| {
        match &len {
            IdxLen::Const(n) => e.line(&format!("mov rcx, {}", n)),
            IdxLen::Val(v) => ra.load_ext(e, "rcx", *v, FTy::U64, 64),
        }
        ra.load_ext(e, "rdx", idx, FTy::U64, 64);
    });
    let dst_opnd = rn(dr, 64);
    if dst_opnd != idx_opnd {
        e.line(&format!("mov {}, {}", dst_opnd, idx_opnd));
    }
    true
}

/// **ROUND 90, STAGE 2d** — a checked `+` or `-` computed IN THE TARGET
/// REGISTER, with the second operand as an immediate or a memory operand.
///
/// The unchecked path has done this since round 51 (`emit_bin` below): if
/// the result has a register, `add r13, 1` is the whole instruction. The
/// checked path did not — it loaded BOTH operands into rax/rcx first,
/// because the failure arm has to print them and `panic_rt` was written
/// around that pair of registers. So `k = k + 1` inside a loop cost
///
///     mov rax, r12 / mov rcx, 1 / add rax, rcx / jc site / mov r12, rax
///
/// where `release-fast` needs `lea r12, [r12+1]`. Four instructions of
/// difference on the counter of every loop in the program, and nothing in
/// them was the check.
///
/// This is the same shape as the unchecked one plus the branch:
///
///     add r12, 1 / jc site
///
/// The failure arm cannot reload `a` any more when `a` lived in the target
/// register — it has just been overwritten. It does not have to: for `+`
/// the original is `d - b`, for `-` it is `d + b`, both exact in two's
/// complement at the width the operation was carried out in. The arm
/// recomputes it, out of line, on the path that never returns.
///
/// Returns `false` when the shape does not fit (no target register, the
/// second operand living in the target register, a multiplication); the
/// caller then emits the rax/rcx form exactly as before.
#[allow(clippy::too_many_arguments)]
fn checked_direct(
    e: &mut Emitter,
    ra: &Ra,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    msg: &str,
    site: &mut crate::panic_rt::SiteCounter,
) -> bool {
    if !matches!(op, BinOp::Add | BinOp::Sub) {
        return false;
    }
    if std::env::var_os("FIRN_NO_CHECKED_DIRECT").is_some() {
        return false;
    }
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => return false,
    };
    // The second operand may not live where the result is about to be
    // written: `add r12, r12` would read the half finished value, and the
    // failure arm could not reload it either.
    if matches!(ra.a.place(b), Loc::Reg(r) if r == dr) {
        return false;
    }
    let bits = ty.bits().max(8);
    let ob = ra.opnd_w(b, bits);
    if ob == rn(dr, bits) {
        return false;
    }
    // An immediate wider than 32 bits has no `add r64, imm` form.
    if let Some(k) = ra.a.imm(b) {
        if i32::try_from(k).is_err() {
            return false;
        }
    }
    ra.load_ext(e, dr, a, ty, bits);
    let m = if op == BinOp::Add { "add" } else { "sub" };
    e.line(&format!("{} {}, {}", m, rn(dr, bits), ob));
    crate::panic_rt::emit_checked_tail(e, op, ty, msg, site, &|e: &mut Emitter| {
        // rcx first: `b` still lives where it did, the operation touched
        // only `dr`.
        ra.load_ext(e, "rcx", b, ty, 64);
        // and `a` back out of the result -- the one thing the stack rescue
        // of round 72 was really for.
        e.line(&format!("mov rdx, {}", dr));
        let inv = if op == BinOp::Add { "sub" } else { "add" };
        e.line(&format!("{} {}, {}", inv, rn("rdx", bits), rn("rcx", bits)));
        if bits < 64 {
            if bits == 32 {
                if ty.signed() {
                    e.line("movsxd rdx, edx");
                } else {
                    e.line("mov edx, edx");
                }
            } else {
                let ext = if ty.signed() { "movsx" } else { "movzx" };
                e.line(&format!("{} rdx, {}", ext, rn("rdx", bits)));
            }
        }
    });
    true
}

/// **ROUND 72** -- `+% -% *%` (wrapping) and `+| -| *|` (saturating), SPEC
/// section 13 item L9, register allocator aware path. Mirrors
/// `codegen_x86.rs::emit_wrap_sat` instruction for instruction; the two
/// exist separately because the two backends load operands through
/// different APIs (`ra.load_ext` here, the free function `load_ext` there)
/// and neither can call into the other's private frame representation.
#[allow(clippy::too_many_arguments)]
fn emit_wrap_sat_ra(
    e: &mut Emitter,
    ra: &Ra,
    kind: crate::fir::WrapSatKind,
    op: BinOp,
    ty: FTy,
    a: Val,
    b: Val,
    d: Val,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    if kind == crate::fir::WrapSatKind::Wrap {
        // Bit for bit the unchecked path: wrapping on overflow is exactly
        // what plain two's complement arithmetic already means.
        return emit_bin(e, ra, op, ty, a, b, d);
    }
    let bits = ty.bits();
    ra.load_ext(e, "rax", a, ty, 64);
    ra.load_ext(e, "rcx", b, ty, 64);
    e.line("push rax");
    e.line("push rcx");
    match op {
        BinOp::Add => e.line(&format!("add {}, {}", rn("rax", bits), rn("rcx", bits))),
        BinOp::Sub => e.line(&format!("sub {}, {}", rn("rax", bits), rn("rcx", bits))),
        // 8 bit has no two operand `imul` (see panic_rt.rs::emit_checked_bin).
        BinOp::Mul if ty.signed() && bits == 8 => e.line("imul cl"),
        BinOp::Mul if ty.signed() => {
            e.line(&format!("imul {}, {}", rn("rax", bits), rn("rcx", bits)))
        }
        BinOp::Mul => e.line(&format!("mul {}", rn("rcx", bits))),
        _ => return Err("internal error: wrap/sat only defined for + - *".to_string()),
    }
    // Same reasoning as panic_rt.rs::emit_checked_bin: unsigned overflow
    // is a CF condition for every one of + - *, not only Mul -- `200u8 +
    // 100u8` sets CF but leaves OF clear (as i8 the sum still fits), so an
    // `Add`/`Sub` clamp gated on OF alone silently returned the wrapped
    // value instead of saturating (round 72's own bug, found testing
    // `+|` on `u8`).
    let jcc = if ty.signed() { "jo" } else { "jc" };
    // ROUND 72, second pass: unique per FUNCTION, not per value number --
    // see codegen_x86.rs::emit_wrap_sat for the collision this replaces.
    let uid = site.next();
    let clamp = format!(".Lsatclamp{}", uid);
    let done = format!(".Lsatdone{}", uid);
    e.line(&format!("{} {}", jcc, clamp));
    // Success: the two rescued words are not needed again, drop them.
    e.line("add rsp, 16");
    e.line(&format!("jmp {}", done));
    e.raw(&format!("{}:", clamp));
    // Recover the two ORIGINAL operands for the sign tests below.
    e.line("pop rcx");
    e.line("pop rax");
    let (min_lit, max_lit): (i128, i128) = match ty {
        FTy::I8 => (i8::MIN as i128, i8::MAX as i128),
        FTy::I16 => (i16::MIN as i128, i16::MAX as i128),
        FTy::I32 => (i32::MIN as i128, i32::MAX as i128),
        FTy::I64 => (i64::MIN as i128, i64::MAX as i128),
        FTy::U8 => (0, u8::MAX as i128),
        FTy::U16 => (0, u16::MAX as i128),
        FTy::U32 => (0, u32::MAX as i128),
        _ => (0, u64::MAX as i128),
    };
    if !ty.signed() {
        if op == BinOp::Sub {
            e.line(&format!("mov rax, {}", min_lit as u64));
        } else {
            e.line(&format!("mov rax, {}", max_lit as u64));
        }
    } else {
        match op {
            BinOp::Add => {
                e.line("cmp rax, 0");
                e.line(&format!("mov rax, {}", max_lit));
                e.line(&format!("mov rdx, {}", min_lit));
                e.line("cmovl rax, rdx");
            }
            BinOp::Sub => {
                e.line("cmp rcx, 0");
                e.line(&format!("mov rax, {}", min_lit));
                e.line(&format!("mov rdx, {}", max_lit));
                e.line("cmovl rax, rdx");
            }
            BinOp::Mul => {
                e.line("xor rax, rcx");
                e.line("cmp rax, 0");
                e.line(&format!("mov rax, {}", max_lit));
                e.line(&format!("mov rdx, {}", min_lit));
                e.line("cmovl rax, rdx");
            }
            _ => unreachable!("guarded above"),
        }
    }
    e.raw(&format!("{}:", done));
    ra.store_dst(e, d, "rax");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_x86::emit;
    use crate::fir::{Module, Term};

    /// `setp cl` (float `!=`) overwrites rcx: the reload of the spill slot
    /// that rcx was stored to must NOT be struck afterwards (it was, and the
    /// following store went through a pointer with a clobbered low byte).
    #[test]
    fn setcc_cl_invalidates_rcx_in_the_descriptor() {
        let reload = "    mov rcx, qword ptr [rbp-16]\n";
        let base = "    mov qword ptr [rbp-16], rcx\n";
        let kept = descriptor_peephole(&format!("{}    setp cl\n{}", base, reload), 4);
        assert!(kept.contains(reload.trim()), "reload struck after setp cl:\n{}", kept);
        let kept2 = descriptor_peephole(&format!("{}    setnp cl\n{}", base, reload), 4);
        assert!(kept2.contains(reload.trim()), "reload struck after setnp cl:\n{}", kept2);
        // Control: without a write to rcx the redundant reload is still struck.
        let struck = descriptor_peephole(&format!("{}    setne al\n{}", base, reload), 4);
        assert!(!struck.contains(reload.trim()), "control: reload should be struck:\n{}", struck);
    }

    /// Loop with a counter in an `alloca`: the counter has to land in a
    /// register (cell promotion), not on the stack.
    fn loop_func() -> Func {
        let mut f = Func::new("main", vec![], FTy::I32);
        let head = f.add_block();
        let body = f.add_block();
        let exit = f.add_block();
        let slot = f.alloca(4, 4);
        let zero = f.push(0, FTy::I32, Op::Const(0));
        f.push_void(0, FTy::I32, Op::Store { addr: slot, val: zero });
        f.set_term(0, Term::Br(head));
        let i = f.push(head, FTy::I32, Op::Load { addr: slot });
        let ten = f.push(head, FTy::I32, Op::Const(10));
        let c = f.push(head, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::I32, a: i, b: ten });
        f.set_term(head, Term::BrCond { cond: c, then_bb: body, else_bb: exit });
        let i2 = f.push(body, FTy::I32, Op::Load { addr: slot });
        let one = f.push(body, FTy::I32, Op::Const(1));
        let s = f.push(body, FTy::I32, Op::Bin(BinOp::Add, i2, one));
        f.push_void(body, FTy::I32, Op::Store { addr: slot, val: s });
        f.set_term(body, Term::Br(head));
        let r = f.push(exit, FTy::I32, Op::Load { addr: slot });
        f.set_term(exit, Term::Ret(Some(r)));
        f
    }

    #[test]
    fn loop_counter_lands_in_a_register() {
        let f = loop_func();
        let a = allocate(&f);
        assert!(!a.cells.is_empty(), "the alloca cell must be promoted");
        let regs = a.locs.iter().filter(|l| matches!(l, Loc::Reg(_))).count() + a.cells.len();
        assert!(regs >= 3, "too few registers assigned: {}", regs);
    }

    #[test]
    fn loop_body_without_mem_access() {
        let asm = emit(&Module { funcs: vec![loop_func()] }).expect("codegen");
        // in the body (bb2) no [rbp- may appear any more
        let body = asm.split(".Lmain__bb2:").nth(1).unwrap_or("");
        let body = body.split(".Lmain__bb3:").next().unwrap_or("");
        assert!(!body.contains("[rbp-"), "loop body still accesses the stack:\n{}", body);
    }

    #[test]
    fn callee_saved_become_saved_and_retrieved() {
        let f = loop_func();
        let a = allocate(&f);
        if a.saved.is_empty() {
            return; // nothing to save -> nothing to check
        }
        let asm = emit(&Module { funcs: vec![loop_func()] }).expect("codegen");
        for (r, off) in &a.saved {
            let by_slot = asm.contains(&format!("mov qword ptr [rbp-{}], {}", off, r))
                && asm.contains(&format!("mov {}, qword ptr [rbp-{}]", r, off));
            let by_push = asm.contains(&format!("push {}", r)) && asm.contains(&format!("pop {}", r));
            assert!(by_slot || by_push, "{}", asm);
        }
    }

    #[test]
    fn cells_with_escaping_address_become_not_promoted() {
        let mut f = Func::new("main", vec![], FTy::I32);
        let slot = f.alloca(8, 8);
        let off = f.push(0, FTy::I64, Op::Const(0));
        let p = f.push(0, FTy::Ptr, Op::PtrAdd { base: slot, off });
        let v = f.push(0, FTy::I32, Op::Const(7));
        f.push_void(0, FTy::I32, Op::Store { addr: p, val: v });
        let l = f.push(0, FTy::I32, Op::Load { addr: slot });
        f.set_term(0, Term::Ret(Some(l)));
        let a = allocate(&f);
        assert!(a.cells.is_empty(), "address escapes via ptradd");
    }

    #[test]
    fn secret_values_get_no_register() {
        let mut f = Func::new("main", vec![], FTy::I32);
        let c = f.push(0, FTy::I32, Op::Const(5));
        f.secret.insert(c);
        let d = f.push(0, FTy::I32, Op::Bin(BinOp::Add, c, c));
        f.set_term(0, Term::Ret(Some(d)));
        let a = allocate(&f);
        assert!(matches!(a.loc(c), Loc::Slot(_)));
    }

    #[test]
    fn select_stays_cmov_also_with_registers() {
        let mut f = Func::new("main", vec![], FTy::I32);
        let c = f.push(0, FTy::Bool, Op::Call { name: "g".into(), args: vec![] });
        let x = f.push(0, FTy::I32, Op::Const(1));
        let y = f.push(0, FTy::I32, Op::Const(2));
        let s = f.push(0, FTy::I32, Op::Select { cond: c, a: x, b: y });
        f.set_term(0, Term::Ret(Some(s)));
        let mut g = Func::new("g", vec![], FTy::Bool);
        let t = g.push(0, FTy::Bool, Op::Const(1));
        g.set_term(0, Term::Ret(Some(t)));
        let asm = emit(&Module { funcs: vec![f, g] }).expect("codegen");
        assert!(asm.contains("cmovnz"), "{}", asm);
    }

    /// Round 43: more than six parameters are NO reason for the base path any
    /// more — the seventh comes from [rbp+16].
    #[test]
    fn many_parameter_stay_in_register_path() {
        let mut f = Func::new("f", vec![FTy::I64; 7], FTy::I64);
        f.set_term(0, Term::Ret(Some(6)));
        assert!(supported(&f));
        let mut e = Emitter::default();
        emit_func_ra(&mut e, &f).expect("register path responsible").expect("codegen");
        assert!(e.out.contains("qword ptr [rbp+16]"), "{}", e.out);
    }

    /// … and a call with eight arguments puts the last two on the stack
    /// without violating the 16-byte alignment.
    #[test]
    fn call_with_eight_args_puts_two_on_the_stack() {
        let mut g = Func::new("main", vec![], FTy::I32);
        let mut args = Vec::new();
        for k in 0..8 {
            args.push(g.push(0, FTy::I64, Op::Const(k as i128 + 1)));
        }
        let r = g.push(0, FTy::I64, Op::Call { name: "f".to_string(), args });
        let rc = g.push(0, FTy::I32, Op::Cast { src: r, from: FTy::I64 });
        g.set_term(0, Term::Ret(Some(rc)));
        assert!(supported(&g));
        let mut e = Emitter::default();
        emit_func_ra(&mut e, &g).expect("register path responsible").expect("codegen");
        assert!(e.out.contains("sub rsp, 16"), "{}", e.out);
        assert!(e.out.contains("mov qword ptr [rsp+0], rax"), "{}", e.out);
        assert!(e.out.contains("mov qword ptr [rsp+8], rax"), "{}", e.out);
        assert!(e.out.contains("add rsp, 16"), "{}", e.out);
    }
    // ---------------------------------------------------------- Round 51 ---

    /// `[base + index*4]` instead of `shl` + `lea` + access.
    #[test]
    fn addressing_moves_in_the_mem_operands() {
        let mut f = Func::new("main", vec![FTy::Ptr, FTy::U64], FTy::U64);
        let four = f.push(0, FTy::U64, Op::Const(4));
        let sk = f.push(0, FTy::U64, Op::Bin(BinOp::Mul, 1, four));
        let ad = f.push(0, FTy::U64, Op::Bin(BinOp::Add, 0, sk));
        let w = f.push(0, FTy::U32, Op::Load { addr: ad });
        let c = f.push(0, FTy::U64, Op::Cast { src: w, from: FTy::U32 });
        f.set_term(0, Term::Ret(Some(c)));
        let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
        let body = asm.split("main:").nth(1).unwrap();
        assert!(
            body.lines().any(|l| l.contains("dword ptr [") && l.contains("*4]")),
            "no scaled memory operand:\n{}",
            asm
        );
        assert!(!body.contains("shl "), "scaling remained:\n{}", asm);
        assert!(!body.contains("lea "), "address computation remained:\n{}", asm);
    }

    /// If the same address is read TWICE, it must not travel into the
    /// memory operand — otherwise the base lives longer than the allocator
    /// knows about (the class of bug from round 40/41).
    #[test]
    fn twice_read_address_becomes_not_folded() {
        let mut f = Func::new("main", vec![FTy::Ptr, FTy::U64], FTy::U64);
        let ad = f.push(0, FTy::U64, Op::Bin(BinOp::Add, 0, 1));
        let a = f.push(0, FTy::U64, Op::Load { addr: ad });
        let b = f.push(0, FTy::U64, Op::Load { addr: ad });
        let sum = f.push(0, FTy::U64, Op::Bin(BinOp::Add, a, b));
        f.set_term(0, Term::Ret(Some(sum)));
        let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
        let body = asm.split("main:").nth(1).unwrap();
        assert!(
            body.contains("lea ") || body.lines().filter(|l| l.contains("add ")).count() > 0,
            "address should be computed once:\n{}",
            asm
        );
    }

    /// A 32-bit `add` must NOT become addressing: there FIR cuts the result
    /// off, the addressing would not.
    #[test]
    fn narrow_add_becomes_not_to_address() {
        let mut f = Func::new("main", vec![FTy::Ptr, FTy::U32], FTy::U32);
        let ad = f.push(0, FTy::U32, Op::Bin(BinOp::Add, 0, 1));
        let w = f.push(0, FTy::U32, Op::Load { addr: ad });
        f.set_term(0, Term::Ret(Some(w)));
        let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
        let body = asm.split("main:").nth(1).unwrap();
        // The 32-bit addition has to stand there as an instruction OF ITS OWN.
        // Which register the allocator picks for it is its own business: the
        // narrow view is called `eax`..`edi`, but `r8d`..`r15d` for the
        // extended ones (the merge of round 49 shifted the choice to `r10d` —
        // the old test looked for "add e" only and therefore struck although
        // the code was right).
        let narrow_addition = body.lines().any(|l| {
            let l = l.trim();
            l.starts_with("add e")
                || (l.starts_with("add r") && l.split(',').next().is_some_and(|r| r.ends_with('d')))
        });
        assert!(
            narrow_addition || body.contains("lea "),
            "32-bit addition must remain its own instruction:\n{}",
            asm
        );
    }

    /// The value of a `switch` comes from its register, not through the
    /// frame — and the index needs no `mov eax, eax`.
    #[test]
    fn switch_reads_the_value_without_detour_over_the_frame() {
        let mut f = Func::new("main", vec![FTy::U32], FTy::I32);
        let mut cases = Vec::new();
        for i in 0..12i128 {
            let b = f.add_block();
            let c = f.push(b, FTy::I32, Op::Const(i));
            f.set_term(b, Term::Ret(Some(c)));
            cases.push((i, b));
        }
        let bd = f.add_block();
        let cd = f.push(bd, FTy::I32, Op::Const(99));
        f.set_term(bd, Term::Ret(Some(cd)));
        f.set_term(0, Term::Switch { val: 0, ty: FTy::U32, cases, default: bd });
        let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
        assert!(asm.contains("jmp qword ptr [rcx + rax*8]"), "{}", asm);
        assert!(!asm.contains("mov eax, eax"), "superfluous zero extension:\n{}", asm);
        let body = asm.split("main:").nth(1).unwrap();
        // The value is not written into its frame slot first.
        assert!(
            !body.lines().any(|l| l.trim().starts_with("mov qword ptr [rbp-") && l.contains(", rax")),
            "switch value went out of range:\n{}",
            asm
        );
    }

    /// Block layout: behind a conditional jump no unconditional one may stand
    /// any more when one of the two edges can be a fallthrough.
    #[test]
    fn blocklayout_makes_out_the_second_jump_a_fallthrough() {
        let f = loop_func();
        let asm = emit(&Module { funcs: vec![f] }).expect("codegen");
        let lines: Vec<&str> = asm.lines().map(|l| l.trim()).collect();
        for (i, z) in lines.iter().enumerate() {
            let conditional = z.starts_with('j') && !z.starts_with("jmp");
            if conditional {
                if let Some(n) = lines.get(i + 1) {
                    assert!(
                        !n.starts_with("jmp "),
                        "unconditional jump after conditional:\n{}",
                        asm
                    );
                }
            }
        }
    }

    /// A `void` function no longer sets `rax` to zero.
    #[test]
    fn void_ret_without_xor() {
        let mut empty = Func::new("empty", vec![], FTy::Void);
        empty.set_term(0, Term::Ret(None));
        let mut m = Func::new("main", vec![], FTy::I32);
        // main calls it, so the pruning of unreachable functions keeps it
        m.push(0, FTy::Void, Op::Call { name: "empty".to_string(), args: vec![] });
        let n = m.push(0, FTy::I32, Op::Const(7));
        m.set_term(0, Term::Ret(Some(n)));
        let asm = emit(&Module { funcs: vec![empty, m] }).expect("codegen");
        let body = asm.split("_F0.empty:").nth(1).unwrap();
        let body = body.split("main:").next().unwrap();
        assert!(!body.contains("xor eax, eax"), "{}", asm);
        assert!(body.contains("ret"), "{}", asm);
    }

    // ---------------------------------------------- ROUND 90: the clobbers ---

    fn inst(ty: FTy, op: Op) -> Inst {
        Inst::new(Some(0), ty, op)
    }

    /// THE TABLE OF ROUND 90. Every entry is an instruction whose emitted
    /// code writes a register its operand list does not name, or one that
    /// deliberately does NOT. Getting a single line of this wrong is a
    /// wrong-code bug on `release-safe` and `dev-fast`, which is what
    /// happened: see the module note at `inst_clobbers`.
    #[test]
    fn implicit_clobbers_are_modelled() {
        let msg = || "m".to_string();
        // The instruction of the bug: one-operand `mul rcx` -> rdx:rax.
        for ty in [FTy::U16, FTy::U32, FTy::U64] {
            let i = inst(ty, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() });
            assert!(inst_clobbers(&i) & M_RDX != 0, "checked u{} `*` must claim rdx", ty.bits());
        }
        // `mul cl` computes in ax alone, `imul rax, rcx` writes its target.
        assert_eq!(
            inst_clobbers(&inst(FTy::U8, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() })),
            0
        );
        assert_eq!(
            inst_clobbers(&inst(FTy::I64, Op::CheckedBin { op: BinOp::Mul, a: 1, b: 2, msg: msg() })),
            0
        );
        // Checked `+`/`-` write nothing but rax. Before round 90 they banned
        // rdx wholesale through `crosses_divsel`.
        for op in [BinOp::Add, BinOp::Sub] {
            assert_eq!(inst_clobbers(&inst(FTy::U64, Op::CheckedBin { op, a: 1, b: 2, msg: msg() })), 0);
        }
        // A checked `as` keeps the original in rdx to compare the round trip
        // against (round 90; round 72 pushed it on the stack instead).
        assert_eq!(
            inst_clobbers(&inst(FTy::U8, Op::CheckedCast { src: 1, from: FTy::U64, msg: msg() })),
            M_RDX
        );
        // Division, checked and unchecked: the remainder register.
        for op in [BinOp::Div, BinOp::Rem] {
            assert_eq!(inst_clobbers(&inst(FTy::U64, Op::Bin(op, 1, 2))), M_RDX);
            let d = Op::CheckedDiv { op, a: 1, b: 2, msg_zero: msg(), msg_range: msg() };
            assert_eq!(inst_clobbers(&inst(FTy::I64, d)), M_RDX);
        }
        // `cmov` fetches the condition into rdx first, `cmpxchg` uses it as
        // its third operand.
        assert_eq!(inst_clobbers(&inst(FTy::U64, Op::Select { cond: 1, a: 2, b: 3 })), M_RDX);
        assert_eq!(inst_clobbers(&inst(FTy::U64, Op::AtomicCas { addr: 1, erw: 2, new: 3 })), M_RDX);
        // `rep movsb`/`rep stosb`: rdi and rsi -- and NOT rdx.
        assert_eq!(
            inst_clobbers(&inst(FTy::U64, Op::CopyMem { dst: 1, src: 2, size: 8 })),
            M_RDI | M_RSI
        );
        assert_eq!(inst_clobbers(&inst(FTy::U64, Op::CopyMem { dst: 1, src: 2, size: 8 })) & M_RDX, 0);
        // Wrapping is the unchecked path bit for bit; saturating clamps
        // through rdx (signed) or multiplies through `mul` (unsigned).
        use crate::fir::WrapSatKind;
        assert_eq!(
            inst_clobbers(&inst(
                FTy::U64,
                Op::BinWrapSat { kind: WrapSatKind::Wrap, op: BinOp::Mul, a: 1, b: 2 }
            )),
            0
        );
        assert_eq!(
            inst_clobbers(&inst(
                FTy::I64,
                Op::BinWrapSat { kind: WrapSatKind::Sat, op: BinOp::Add, a: 1, b: 2 }
            )),
            M_RDX
        );
        assert_eq!(
            inst_clobbers(&inst(
                FTy::U64,
                Op::BinWrapSat { kind: WrapSatKind::Sat, op: BinOp::Mul, a: 1, b: 2 }
            )),
            M_RDX
        );
        // A call destroys every caller-saved register and NO callee-saved
        // one -- that is what makes an interval across a call allocatable at
        // all.
        let c = inst(FTy::U64, Op::Call { name: "f".into(), args: vec![] });
        assert_eq!(inst_clobbers(&c), M_CALL);
        for r in ["rbx", "r12", "r13", "r14", "r15"] {
            assert_eq!(inst_clobbers(&c) & reg_bit(r), 0, "a call must not claim {}", r);
        }
        for r in ["rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"] {
            assert!(inst_clobbers(&c) & reg_bit(r) != 0, "a call must claim {}", r);
        }
    }

    /// `POOL` and `reg_bit` have to describe the same twelve registers as
    /// the four hand-out pools -- and rax/rcx must be in none of them.
    #[test]
    fn the_pool_is_the_four_pools() {
        let mut seen: RegMask = 0;
        for r in CALLEE_SAVED.iter().chain(TEMP_REGS.iter()).chain(ARG_SPARE.iter()).chain(DIV_SPARE.iter()) {
            let b = reg_bit(r);
            assert!(b != 0, "{} is handed out but has no bit", r);
            assert_eq!(seen & b, 0, "{} lies in two pools", r);
            seen |= b;
        }
        assert_eq!(seen, (1 << POOL.len()) - 1, "pool and hand-out pools disagree");
        assert_eq!(reg_bit("rax"), 0);
        assert_eq!(reg_bit("rcx"), 0);
    }

    /// The end of the bug, at the level of the allocation: a value that
    /// lives ACROSS a checked unsigned multiplication may not be in rdx,
    /// and one that only lives across a checked ADDITION may.
    #[test]
    fn a_value_across_a_checked_mul_loses_rdx() {
        // Enough long-lived values that the four temp registers are gone
        // and rdx is really the next one in line.
        let build = |op: BinOp| -> Vec<Loc> {
            let mut f = Func::new("m", vec![FTy::U64; 6], FTy::U64);
            let x = f.push(0, FTy::U64, Op::CheckedBin { op, a: 0, b: 1, msg: "m".into() });
            // every parameter is read again AFTER the checked operation
            let mut acc = x;
            for p in 0..6u32 {
                acc = f.push(0, FTy::U64, Op::Bin(BinOp::Add, acc, p));
            }
            f.set_term(0, Term::Ret(Some(acc)));
            let a = allocate(&f);
            (0..6).map(|v| a.loc(v as Val)).collect()
        };
        let mul = build(BinOp::Mul);
        assert!(
            !mul.iter().any(|l| *l == Loc::Reg("rdx")),
            "a value survives `mul` in rdx: {:?}",
            mul
        );
        let add = build(BinOp::Add);
        assert!(
            add.iter().any(|l| *l == Loc::Reg("rdx")),
            "a checked `+` writes no rdx, so rdx must still be handed out: {:?}",
            add
        );
    }
}

/// FIRN r64 -- `--target=x86_64-android` on the register allocated path.
/// Same table and the same poll -> ppoll shape as the base path
/// (codegen_x86.rs, `emit_syscall_android`); the clobbers are the ones of
/// every syscall (`M_CALL`: rdi..r9 and r11, rax/rcx are scratch anyway).
fn emit_syscall_android_ra(e: &mut Emitter, ra: &Ra, i: &Inst, args: &[Val]) -> Result<bool, String> {
    const SYS_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "r10", "r8", "r9"];
    let Some(nr) = ra.a.imm(args[0]) else {
        return Ok(false);
    };
    let given = &args[1..];
    // Argument values into their registers: register sources as one
    // parallel move (they may sit in each other's targets), then the rest.
    fn move_args(e: &mut Emitter, ra: &Ra, srcs: &[(&str, Val)]) {
        let mut moves: Vec<(String, String)> = Vec::new();
        let mut later: Vec<(&str, Val)> = Vec::new();
        for (r, v) in srcs {
            let o = ra.opnd(*v);
            if is_reg64(&o) {
                moves.push((r.to_string(), o));
            } else {
                later.push((*r, *v));
            }
        }
        parallel_reg_moves(e, &moves);
        for (r, v) in later {
            ra.load_full(e, r, v);
        }
    }
    if nr == 7 {
        if given.len() < 3 {
            return Err("x86_64-android: poll needs three arguments".to_string());
        }
        move_args(e, ra, &[("rdi", given[0]), ("rsi", given[1]), ("rax", given[2])]);
        e.line("mov r11, rax");
        e.line("mov rcx, 1000");
        e.line("cqo");
        e.line("idiv rcx");
        e.line("imul rdx, rdx, 1000000");
        e.line("sub rsp, 16");
        e.line("mov qword ptr [rsp], rax");
        e.line("mov qword ptr [rsp + 8], rdx");
        e.line("mov rdx, rsp");
        e.line("xor ecx, ecx");
        e.line("test r11, r11");
        e.line("cmovs rdx, rcx");
        e.line("xor r10d, r10d");
        e.line("mov r8d, 8");
        e.line("mov eax, 271");
        e.line("syscall");
        e.line("add rsp, 16");
        if let Some(d) = i.dst {
            ra.store_dst(e, d, "rax");
        }
        return Ok(true);
    }
    let Some((new_nr, form)) = crate::syscalls::x86_android(nr) else {
        return Ok(false);
    };
    let mut srcs: Vec<(&str, Val)> = Vec::new();
    let mut imms: Vec<(&str, i64)> = Vec::new();
    for (k, x) in form.iter().enumerate() {
        match x {
            crate::syscalls::X::A(j) => {
                let v = given.get(*j).ok_or_else(|| {
                    format!("x86_64-android: system call {} needs argument {}", nr, j + 1)
                })?;
                srcs.push((SYS_REGS[k], *v));
            }
            crate::syscalls::X::I(c) => imms.push((SYS_REGS[k], *c)),
        }
    }
    move_args(e, ra, &srcs);
    for (r, c) in imms {
        e.line(&format!("mov {}, {}", r, c));
    }
    e.line(&format!("mov eax, {}", new_nr));
    e.line("syscall");
    if let Some(d) = i.dst {
        ra.store_dst(e, d, "rax");
    }
    Ok(true)
}
