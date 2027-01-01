// SPDX-License-Identifier: MPL-2.0
//! Register pools, masks and per-instruction clobber/pin sets.

use super::*;

/// Does the value `v` write into the physical register `r`? (Round 41 — check
/// for the cell alias.)
pub(super) fn used_register(alloc: &Alloc, v: Val, r: &'static str) -> bool {
    if let Some(rc) = alloc.cells.get(&v) {
        if *rc == r {
            return true;
        }
    }
    matches!(alloc.locs.get(v as usize), Some(Loc::Reg(x)) if *x == r)
}

/// callee-saved registers that may get handed out (prologue/epilogue save).
pub(super) const CALLEE_SAVED: [&str; 5] = ["rbx", "r12", "r13", "r14", "r15"];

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
pub(super) const FP_POOL: [&str; 12] = [
    "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12",
    "xmm13", "xmm14", "xmm15",
];

/// Is this slot an SSE register?
pub(crate) fn is_xmm(r: &str) -> bool {
    r.starts_with("xmm")
}

/// Is this OPERAND exactly one register? (`xmmword ptr [...]` also starts with
/// `xmm` -- hence this second question.)
pub(super) fn is_xmm_reg(o: &str) -> bool {
    o.starts_with("xmm") && !o.contains(' ')
}

/// caller-saved register for intervals that enclose NO `call`/`syscall`:
/// in that case neither the call itself nor the build-up of its argument
/// list (rdi, rsi, rdx, rcx, r8, r9, r10) can destroy the value.
pub(super) const TEMP_REGS: [&str; 4] = ["r11", "r10", "r9", "r8"];

/// Argument registers that become free as long as the interval crosses no
/// `call`/`syscall` and no `copymem`/`secure_zero` (see `Iv`).
pub(super) const ARG_SPARE: [&str; 2] = ["rsi", "rdi"];

/// On top of that `rdx` is used by `div`/`rem`/`select` as a scratch
/// register — only intervals that cross none of this may carry it.
pub(super) const DIV_SPARE: [&str; 1] = ["rdx"];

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
pub(super) const POOL: [&str; 12] = [
    "rbx", "r12", "r13", "r14", "r15", "r11", "r10", "r9", "r8", "rsi", "rdi", "rdx",
];

pub(super) const INDIRECT_CALL_HOMES: [&str; 7] = ["rbx", "r12", "r13", "r14", "r15", "r10", "r11"];

/// A set of [`POOL`] registers.
pub(super) type RegMask = u16;

pub(super) const M_RBX: RegMask = 1 << 0;

pub(super) const M_R12: RegMask = 1 << 1;

pub(super) const M_R13: RegMask = 1 << 2;

pub(super) const M_R14: RegMask = 1 << 3;

pub(super) const M_R15: RegMask = 1 << 4;

pub(super) const M_R11: RegMask = 1 << 5;

pub(super) const M_R10: RegMask = 1 << 6;

pub(super) const M_R9: RegMask = 1 << 7;

pub(super) const M_R8: RegMask = 1 << 8;

pub(super) const M_RSI: RegMask = 1 << 9;

pub(super) const M_RDI: RegMask = 1 << 10;

pub(super) const M_RDX: RegMask = 1 << 11;

/// Everything a `call` destroys. The five callee-saved ones survive it (the
/// prologue/epilogue of the callee saves them), which is why they are not in
/// here and why an interval that crosses a call can still get one.
pub(super) const M_CALL: RegMask = M_R11 | M_R10 | M_R9 | M_R8 | M_RSI | M_RDI | M_RDX;

/// Only a call loses the `xmm` registers. A division or `rep movsb` takes single integer registers out of
/// `M_CALL`, so "any bit of `M_CALL`" would keep floats in the frame around every one of them.
pub(super) fn destroys_xmm(killed: RegMask) -> bool {
    killed & M_CALL == M_CALL
}

/// `rep movsb`/`rep stosb`: `rdi`, `rsi` (and `rcx`, which is not in the pool).
pub(super) const M_MEMOP: RegMask = M_RDI | M_RSI;

/// Bit of a pool register; 0 for anything that is not in the pool.
pub(super) fn reg_bit(r: &str) -> RegMask {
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
pub(super) fn inst_clobbers(i: &Inst) -> RegMask {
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
        // The one operand `mul` of `__mulhi64`.
        Op::Simd { kind: crate::simd::SimdKind::MulHi64, .. } => M_RDX,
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
        // The template and its operands (`inline_asm.rs`).
        Op::Asm { .. } => asm_clobbers(&i.op),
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
pub(super) fn op_pins(op: &Op, out: &mut Vec<Val>) {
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
        // Inputs are loaded one after the other, output pointers are read behind the template.
        Op::Asm { ins, outs, .. } => {
            out.extend_from_slice(ins);
            out.extend_from_slice(outs);
        }
        Op::BinWrapSat { a, b, .. } => {
            out.push(*a);
            out.push(*b);
        }
        _ => {}
    }
}
