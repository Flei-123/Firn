// SPDX-License-Identifier: MPL-2.0
//! **Round 83** — the checked arithmetic of round 72 on the SECOND machine
//! (`docs/ROUND80.md` §7, SPEC §13 item `L9`).
//!
//! Round 72 built checked `+ - * / %` and a checked narrowing `as` for
//! x86-64 (`panic_rt.rs`). Round 80 gave the compiler an aarch64 backend
//! but was written while round 72 sat on an unmerged branch, so the A64
//! code generator had no arm for the four operations at all. This file is
//! that arm — the same promise on both machines, or the promise is worth
//! nothing.
//!
//! ## What is shared with the x86 side and what is not
//!
//! SHARED: the site table (`panic_table.rs`), machine independent data. A
//! program's panic MESSAGE is the same octet sequence on both machines.
//!
//! NOT SHARED: everything that is instructions. The trampoline below is
//! A64, the flag conditions are A64's (`b.vs` for signed overflow, `b.cs`
//! / `b.cc` for the unsigned carry/borrow), and the multiplication asks
//! `smulh`/`umulh` for the upper half instead of reading a flag x86 sets
//! for free.
//!
//! ## Widths
//!
//! A64 has no 8- and 16-bit arithmetic and therefore no 8- or 16-bit
//! flags. `adds w9, w9, w10` on two `i8` values cannot overflow 32 bits at
//! all, so the answer for those widths is not a flag but a RANGE CHECK on
//! the exact result (`sxtb`/`uxtb`/`sxth`/`uxth` and compare). 32 and 64
//! bit use the flags, exactly as x86 does. A 32-bit multiplication is
//! computed at 64 bits (`mul` of two extended operands is the exact
//! product) and range checked the same way; only the 64-bit
//! multiplication needs `smulh`/`umulh`.
//!
//! ## Calling convention of the trampoline
//!
//! `x0` = record of the site, `x2` = a, `x3` = b. It never returns.

use crate::codegen_x86::Emitter;
use crate::fir::{BinOp, FTy};
use crate::panic_rt::{
    SiteCounter, PANIC_CAST, PANIC_DIV0, PANIC_DIV_OVERFLOW, PANIC_INDEX, TRAMPOLINE, TRAMPOLINE_INDEX,
};
use crate::panic_table::intern;

/// Scratch registers of this file. They are the same ones
/// `codegen_a64.rs` uses for `A`/`B`/`C`/`T1`, plus `x15`/`x16`/`x17`,
/// which no value of that backend ever lives in (every FIR value sits in
/// the frame there).
const A: &str = "x9";
const B: &str = "x10";
const T: &str = "x15";
const U: &str = "x16";

fn wn(r: &str) -> String {
    format!("w{}", &r[1..])
}

/// The register at the computing width — `w` below 33 bits, `x` above.
fn rw(r: &str, bits: u32) -> String {
    if bits <= 32 {
        wn(r)
    } else {
        r.to_string()
    }
}

/// The shared out-of-line trampoline, written ONCE per object file
/// (`codegen_a64.rs::emit`, only when a site is registered). On entry `x0` =
/// record (`panic_table.rs`), `x2`/`x3` = the two values. It prints the same
/// text and exits with the same code as the x86 one: `tools/checked/run.sh`
/// compares them octet for octet.
pub(crate) fn trampoline_asm(stack: bool) -> String {
    match crate::panic_table::layout() {
        crate::panic_table::Layout::Whole => foreign_ending_asm(),
        crate::panic_table::Layout::Parts => hosted_ending_asm(stack),
    }
}

const STACK_PRINTER: &str = include_str!("../../lib/panicrt/stack_a64.s");

/// The trampoline is entered by `bl` when a stack is printed: `x30` is the
/// site, `x1` the link register of a frameless leaf (`panic_stack/`). Neither
/// the formatter nor the kernel touches `x5`/`x6`; `x29` stays untouched.
const KEEP_SITE: &str = "    mov x5, x30\n    mov x6, x1\n";
const WALK_SITE: &str = "    mov x0, x5\n    mov x1, x29\n    mov x2, x6\n    bl .Lstk_a64_walk\n";

/// The A64 twin of `panic_rt.rs::foreign_ending_asm`: `x0..x4` are the five
/// arguments of a `#[panic_handler]` in AAPCS64 order, `x5` the signedness.
fn foreign_ending_asm() -> String {
    let callee = crate::panic_rt::handler()
        .map_or(crate::panic_rt::OSUM_PANIC.to_string(), |h| crate::codegen_x86::label(&h));
    let mut s = String::new();
    for (label, _) in crate::panic_rt::entries() {
        s.push_str(&format!("{}:\n", label));
        s.push_str("    ldr w1, [x0, #4]\n");
        s.push_str("    ldr w4, [x0, #8]\n");
        s.push_str("    ldr w5, [x0, #12]\n");
        s.push_str("    ldr w9, [x0]\n");
        s.push_str(&address_asm("x0", crate::panic_table::TEXTS));
        s.push_str("    add x0, x0, x9\n");
        s.push_str(&format!("    bl {}\n", callee));
        // A handler is not supposed to come back; `brk` is what `ud2` is on x86.
        s.push_str(if crate::prof::is_kernel() { "    brk #0\n" } else { EXIT });
    }
    s
}

fn address_asm(reg: &str, label: &str) -> String {
    format!("    adrp {r}, {l}\n    add {r}, {r}, :lo12:{l}\n", r = reg, l = label)
}

fn hosted_ending_asm(stack: bool) -> String {
    let mut s = String::new();
    for (label, words) in crate::panic_rt::entries() {
        s.push_str(&format!("{}:\n    mov w20, #{}\n", label, words));
        if crate::panic_rt::index_used() && *label == TRAMPOLINE {
            s.push_str("    b .Lpanic_a64_print\n");
        }
    }
    // `sub sp, sp, #imm` takes 12 bits; a long path needs the register form.
    s.push_str(".Lpanic_a64_print:\n");
    if stack {
        s.push_str(KEEP_SITE);
    }
    s.push_str(&format!("    mov w9, #{}\n", crate::panic_table::buffer_size().min(65520)));
    s.push_str(FORMATTER);
    if stack {
        s.push_str(WALK_SITE);
    }
    s.push_str(EXIT);
    s.push_str(".Lpanic_a64_text:\n");
    s.push_str(&address_asm("x16", crate::panic_table::STRINGS));
    s.push_str("    add x16, x16, x0, lsl #3\n    ldr w17, [x16]\n    ldr w26, [x16, #4]\n");
    s.push_str(&address_asm("x16", crate::panic_table::TEXTS));
    s.push_str(APPENDERS);
    if stack {
        s.push_str(STACK_PRINTER);
    }
    s
}

/// exit_group(101)
const EXIT: &str = "    mov x0, #101\n    mov x8, #94\n    svc #0\n    brk #0\n";

/// `x25` = write position, `x24` = start of the buffer, `x19` = record,
/// `x21`/`x22` = the two values, `x23` = 1 when they are unsigned, `w20` =
/// string id of the opening words. Nothing is saved: it never returns.
const FORMATTER: &str = "    mov x19, x0
    mov x21, x2
    mov x22, x3
    ldrh w23, [x19, #10]
    sub sp, sp, x9
    mov x24, sp
    mov x25, sp
    ldrh w0, [x19, #8]
    bl .Lpanic_a64_text
    ldr w0, [x19]
    cbz x0, .Lpanic_a64_values
    ldrh w0, [x19, #6]
    bl .Lpanic_a64_text
    ldr w0, [x19]
    bl .Lpanic_a64_colon_dec
    ldrh w0, [x19, #4]
    bl .Lpanic_a64_colon_dec
.Lpanic_a64_values:
    mov w0, w20
    bl .Lpanic_a64_text
    mov x0, x21
    bl .Lpanic_a64_dec
    add w0, w20, #1
    bl .Lpanic_a64_text
    mov x0, x22
    bl .Lpanic_a64_dec
    mov w26, #41
    strb w26, [x25], #1
    mov w26, #10
    strb w26, [x25], #1
    mov x0, #2
    mov x1, x24
    sub x2, x25, x24
    mov x8, #64
    svc #0
";

/// The copy loop of `.Lpanic_a64_text` (`x16` + `w17` = text, `w26` = length,
/// never 0) and the decimal digits of `x0`. `neg` on `i64::MIN` gives the
/// right magnitude as an unsigned pattern, so `udiv` is correct for it too.
const APPENDERS: &str = "    add x16, x16, x17
.Lpanic_a64_copy:
    ldrb w17, [x16], #1
    strb w17, [x25], #1
    sub w26, w26, #1
    cbnz w26, .Lpanic_a64_copy
    ret
.Lpanic_a64_colon_dec:
    mov w26, #58
    strb w26, [x25], #1
.Lpanic_a64_dec:
    cbnz x23, .Lpanic_a64_dec_digits
    tbz x0, #63, .Lpanic_a64_dec_digits
    mov w26, #45
    strb w26, [x25], #1
    neg x0, x0
.Lpanic_a64_dec_digits:
    mov x27, x25
    mov x28, #10
.Lpanic_a64_dec_loop:
    udiv x17, x0, x28
    msub x16, x17, x28, x0
    add w16, w16, #48
    strb w16, [x25], #1
    mov x0, x17
    cbnz x0, .Lpanic_a64_dec_loop
    sub x16, x25, #1
.Lpanic_a64_dec_revloop:
    cmp x27, x16
    b.ge .Lpanic_a64_dec_done
    ldrb w17, [x27]
    ldrb w26, [x16]
    strb w26, [x27]
    strb w17, [x16]
    add x27, x27, #1
    sub x16, x16, #1
    b .Lpanic_a64_dec_revloop
.Lpanic_a64_dec_done:
    ret
";

/// Branches into the trampoline at `entry` with the convention it expects.
/// `a_reg` and `b_reg` hold the two ORIGINAL operand values (64 bits,
/// extended the way the type reads them); none of them is x0, x2 or x3.
fn trampoline_jump(e: &mut Emitter, entry: &str, code: u64, msg: &str, a_reg: &str, b_reg: &str, unsigned: bool) {
    let record = intern(msg, code, unsigned);
    e.line(&format!("mov x2, {}", a_reg));
    e.line(&format!("mov x3, {}", b_reg));
    e.line(&format!("adrp x0, {}", record));
    e.line(&format!("add x0, x0, :lo12:{}", record));
    e.line(&format!("b {}", entry));
}

fn panic_code_of(op: BinOp) -> u64 {
    match op {
        BinOp::Add => crate::panic_rt::PANIC_ADD,
        BinOp::Sub => crate::panic_rt::PANIC_SUB,
        BinOp::Mul => crate::panic_rt::PANIC_MUL,
        _ => unreachable!("panic_code_of only ever sees Add/Sub/Mul"),
    }
}

/// `dst = the value in `src` cut to `ty`'s width and read back the way
/// `ty` reads it`. The one operation the range check is built out of.
fn extend_to(e: &mut Emitter, dst: &str, src: &str, ty: FTy) {
    match (ty.signed(), ty.bits()) {
        (true, 8) => e.line(&format!("sxtb {}, {}", dst, wn(src))),
        (true, 16) => e.line(&format!("sxth {}, {}", dst, wn(src))),
        (true, 32) => e.line(&format!("sxtw {}, {}", dst, wn(src))),
        (false, 8) => e.line(&format!("uxtb {}, {}", wn(dst), wn(src))),
        (false, 16) => e.line(&format!("uxth {}, {}", wn(dst), wn(src))),
        (false, 32) => e.line(&format!("mov {}, {}", wn(dst), wn(src))),
        (_, _) => {
            if dst != src {
                e.line(&format!("mov {}, {}", dst, src))
            }
        }
    }
}

/// Emits `+ - *`, CHECKED. Precondition: `x9` = a and `x10` = b, both
/// already extended to 64 bits the way `ty` reads them (`load_ext(.., 64)`
/// in `codegen_a64.rs` produces exactly that). The result is left in `x9`.
pub(crate) fn emit_checked_bin(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    msg: &str,
    site: &mut SiteCounter,
) {
    let bits = ty.bits();
    let uid = site.next();
    let ok = format!(".Lchkok{}", uid);
    let bad = format!(".Lchksite{}", uid);
    // The two originals have to survive the operation: the message names
    // them. x11/x13 are scratch of the A64 backend and hold no FIR value.
    // 64-bit add/sub: the originals are recomputed in the panic block (a = result -/+ b, exact modulo 2^64),
    // so the hot path needs no copies.
    let recompute = bits == 64 && matches!(op, BinOp::Add | BinOp::Sub);
    if !recompute {
        e.line(&format!("mov x11, {}", A));
        e.line(&format!("mov x13, {}", B));
    }
    if bits == 64 && op == BinOp::Mul {
        // 64 bits: the upper half decides. Signed overflow means the high
        // word is not the sign extension of the low one, unsigned means it
        // is not zero. x86 reads a flag `imul`/`mul` set for free; A64
        // computes the half and asks.
        if ty.signed() {
            e.line(&format!("smulh {}, {}, {}", U, A, B));
            e.line(&format!("mul {}, {}, {}", A, A, B));
            e.line(&format!("cmp {}, {}, asr #63", U, A));
            e.line(&format!("b.ne {}", bad));
        } else {
            e.line(&format!("umulh {}, {}, {}", U, A, B));
            e.line(&format!("mul {}, {}, {}", A, A, B));
            e.line(&format!("cbnz {}, {}", U, bad));
        }
    } else if bits == 32 && op == BinOp::Mul {
        // Two 32-bit operands, each already extended to 64: their 64-bit
        // product is EXACT, so the question is a range question and needs
        // no flag at all.
        e.line(&format!("mul {}, {}, {}", A, A, B));
        range_check(e, ty, &bad);
    } else if bits >= 32 {
        let (aw, bw) = (rw(A, bits), rw(B, bits));
        match op {
            BinOp::Add => e.line(&format!("adds {}, {}, {}", aw, aw, bw)),
            BinOp::Sub => e.line(&format!("subs {}, {}, {}", aw, aw, bw)),
            _ => unreachable!("emit_checked_bin only ever sees Add/Sub/Mul"),
        }
        // `adds`/`subs` set V for the SIGNED reading. Unsigned addition
        // overflows when a carry comes out (C=1), unsigned subtraction
        // when a borrow was needed (C=0) -- x86 answers both with one
        // `jc`, A64 spells the borrow the other way round.
        let cond = if ty.signed() {
            "vs"
        } else if op == BinOp::Sub {
            "cc"
        } else {
            "cs"
        };
        e.line(&format!("b.{} {}", cond, bad));
    } else {
        // 8 and 16 bits: A64 has no arithmetic at those widths and
        // therefore no flags for them. Two values that fit into 8 or 16
        // bits cannot overflow a 32-bit operation, so the exact result is
        // there and only its RANGE is in question.
        let (aw, bw) = (wn(A), wn(B));
        match op {
            BinOp::Add => e.line(&format!("add {}, {}, {}", aw, aw, bw)),
            BinOp::Sub => e.line(&format!("sub {}, {}, {}", aw, aw, bw)),
            BinOp::Mul => e.line(&format!("mul {}, {}, {}", aw, aw, bw)),
            _ => unreachable!("emit_checked_bin only ever sees Add/Sub/Mul"),
        }
        // Read the 32-bit result as a full 64-bit number before comparing
        // it against its own truncation -- otherwise a negative sum and
        // its sign extension differ in the upper half for a reason that
        // has nothing to do with overflow.
        e.line(&format!("sxtw {}, {}", A, wn(A)));
        range_check(e, ty, &bad);
    }
    e.line(&format!("b {}", ok));
    e.raw(&format!("{}:", bad));
    if recompute {
        let inv = if op == BinOp::Add { "sub" } else { "add" };
        e.line(&format!("{} x11, {}, {}", inv, A, B));
        e.line(&format!("mov x13, {}", B));
    }
    trampoline_jump(e, TRAMPOLINE, panic_code_of(op), msg, "x11", "x13", !ty.signed());
    e.raw(&format!("{}:", ok));
}

/// Right operand of `emit_checked_direct`: a register, or a constant that fits the 12-bit immediate.
pub(crate) enum Rhs<'a> {
    Reg(&'a str),
    Imm(u64),
}

/// Which checked operations `emit_checked_direct` covers: `+ -` at 32 and 64 bits, `*` at 64.
pub(crate) fn has_direct_form(op: BinOp, ty: FTy) -> bool {
    match op {
        BinOp::Add | BinOp::Sub => matches!(ty.bits(), 32 | 64),
        BinOp::Mul => ty.bits() == 64,
        _ => false,
    }
}

/// r850: checked `+ - *` straight on the registers of the operands, no copies for the panic arm on the hot path. The
/// panic arm fetches the two originals: a sum or difference that overwrote an operand is undone (`a = res -/+ b`,
/// exact modulo the width), a product cannot be, so `rd` must differ from both factors there. Returns false without
/// emitting anything when the registers do not allow it.
pub(crate) fn emit_checked_direct(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    msg: &str,
    site: &mut SiteCounter,
    rd: &str,
    ra: &str,
    rhs: Rhs,
) -> bool {
    let shares = |r: &str| rd == r;
    let fits = match (op, &rhs) {
        (BinOp::Mul, Rhs::Reg(rb)) => !shares(ra) && !shares(rb),
        (BinOp::Mul, Rhs::Imm(_)) => false,
        (_, Rhs::Reg(rb)) => !(shares(ra) && shares(rb)),
        _ => true,
    };
    if !fits || !has_direct_form(op, ty) {
        return false;
    }
    let uid = site.next();
    let ok = format!(".Lchkok{}", uid);
    let bad = format!(".Lchksite{}", uid);
    match (op, &rhs) {
        (BinOp::Mul, Rhs::Reg(rb)) => direct_mul(e, ty, &bad, rd, ra, rb),
        _ => direct_addsub(e, op, ty, &bad, rd, ra, &rhs),
    }
    e.line(&format!("b {}", ok));
    e.raw(&format!("{}:", bad));
    fetch_originals(e, op, ty.bits(), rd, ra, &rhs);
    if ty.bits() == 32 && ty.signed() {
        e.line("sxtw x11, w11");
        e.line("sxtw x13, w13");
    }
    trampoline_jump(e, TRAMPOLINE, panic_code_of(op), msg, "x11", "x13", !ty.signed());
    e.raw(&format!("{}:", ok));
    true
}

/// The upper half of a 64-bit product decides: the sign extension of the low one, or zero.
fn direct_mul(e: &mut Emitter, ty: FTy, bad: &str, rd: &str, ra: &str, rb: &str) {
    let high = if ty.signed() { "smulh" } else { "umulh" };
    e.line(&format!("{} {}, {}, {}", high, U, ra, rb));
    e.line(&format!("mul {}, {}, {}", rd, ra, rb));
    if ty.signed() {
        e.line(&format!("cmp {}, {}, asr #63", U, rd));
        e.line(&format!("b.ne {}", bad));
    } else {
        e.line(&format!("cbnz {}, {}", U, bad));
    }
}

fn direct_addsub(e: &mut Emitter, op: BinOp, ty: FTy, bad: &str, rd: &str, ra: &str, rhs: &Rhs) {
    let bits = ty.bits();
    let mn = if op == BinOp::Add { "adds" } else { "subs" };
    let (d, a) = (rw(rd, bits), rw(ra, bits));
    match rhs {
        Rhs::Reg(rb) => e.line(&format!("{} {}, {}, {}", mn, d, a, rw(rb, bits))),
        Rhs::Imm(c) => e.line(&format!("{} {}, {}, #{}", mn, d, a, c)),
    }
    // Signed overflow sets V, an unsigned carry sets C, an unsigned borrow clears it.
    let cond = if ty.signed() {
        "vs"
    } else if op == BinOp::Sub {
        "cc"
    } else {
        "cs"
    };
    e.line(&format!("b.{} {}", cond, bad));
}

/// First operand into x11, second into x13, at the width of the operation.
fn fetch_originals(e: &mut Emitter, op: BinOp, bits: u32, rd: &str, ra: &str, rhs: &Rhs) {
    let (d, a, first, second) = (rw(rd, bits), rw(ra, bits), rw("x11", bits), rw("x13", bits));
    let inv = if op == BinOp::Add { "sub" } else { "add" };
    match rhs {
        Rhs::Reg(rb) => {
            let b = rw(rb, bits);
            if rd == ra {
                e.line(&format!("{} {}, {}, {}", inv, first, d, b));
                e.line(&format!("mov {}, {}", second, b));
            } else if rd == *rb {
                let (x, y) = if op == BinOp::Add { (&d, &a) } else { (&a, &d) };
                e.line(&format!("sub {}, {}, {}", second, x, y));
                e.line(&format!("mov {}, {}", first, a));
            } else {
                e.line(&format!("mov {}, {}", first, a));
                e.line(&format!("mov {}, {}", second, b));
            }
        }
        Rhs::Imm(c) => {
            if rd == ra {
                e.line(&format!("{} {}, {}, #{}", inv, first, d, c));
            } else {
                e.line(&format!("mov {}, {}", first, a));
            }
            e.line(&format!("movz x13, #{}", c));
        }
    }
}

/// `x9` cut to `ty` and read back: differs from `x9` exactly when the
/// value does not fit. Branches to `bad` in that case.
fn range_check(e: &mut Emitter, ty: FTy, bad: &str) {
    if ty.bits() >= 64 {
        return;
    }
    extend_to(e, T, A, ty);
    e.line(&format!("cmp {}, {}", A, T));
    e.line(&format!("b.ne {}", bad));
}

/// Emits `/` and `%`, CHECKED: division by zero, and for a signed type the
/// `MIN / -1` case. Precondition: `x9` = a, `x10` = b, extended to 64
/// bits. The RESULT (quotient for `Div`, remainder for `Rem`) is left in
/// `x9`.
pub(crate) fn emit_checked_div(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    msg_zero: &str,
    msg_range: &str,
    site: &mut SiteCounter,
) {
    let bits = ty.bits().max(32);
    let uid = site.next();
    let past_zero = format!(".Lchkdivz{}", uid);
    let site_zero = format!(".Lchksitez{}", uid);
    let past_range = format!(".Lchkdivr{}", uid);
    let site_range = format!(".Lchksiter{}", uid);
    e.line(&format!("mov x11, {}", A));
    e.line(&format!("mov x13, {}", B));
    e.line(&format!("cbnz {}, {}", rw(B, bits), past_zero));
    e.raw(&format!("{}:", site_zero));
    trampoline_jump(e, TRAMPOLINE, PANIC_DIV0, msg_zero, "x11", "x13", !ty.signed());
    e.raw(&format!("{}:", past_zero));
    if ty.signed() {
        let min_val: i64 = match ty {
            FTy::I8 => i8::MIN as i64,
            FTy::I16 => i16::MIN as i64,
            FTy::I32 => i32::MIN as i64,
            _ => i64::MIN,
        };
        crate::codegen_a64::imm_into(e, T, min_val);
        e.line(&format!("cmp {}, {}", A, T));
        e.line(&format!("b.ne {}", past_range));
        crate::codegen_a64::imm_into(e, T, -1);
        e.line(&format!("cmp {}, {}", B, T));
        e.line(&format!("b.ne {}", past_range));
        e.raw(&format!("{}:", site_range));
        trampoline_jump(e, TRAMPOLINE, PANIC_DIV_OVERFLOW, msg_range, "x11", "x13", false);
    }
    e.raw(&format!("{}:", past_range));
    // Both operands are already at the computing width and correctly
    // extended; A64 divides in one instruction and gets its remainder out
    // of `msub`, exactly as the unchecked path does.
    let d = if ty.signed() { "sdiv" } else { "udiv" };
    let (aw, bw) = (rw(A, bits), rw(B, bits));
    if op == BinOp::Rem {
        e.line(&format!("{} {}, {}, {}", d, rw(T, bits), aw, bw));
        e.line(&format!("msub {}, {}, {}, {}", aw, rw(T, bits), bw, aw));
    } else {
        e.line(&format!("{} {}, {}, {}", d, aw, aw, bw));
    }
}

/// Emits a checked (narrowing) `as`. Precondition: `x9` holds the source
/// value, extended to 64 bits the way `from` reads it. Leaves the
/// converted value in `x9`.
pub(crate) fn emit_checked_cast(
    e: &mut Emitter,
    from: FTy,
    to: FTy,
    msg: &str,
    site: &mut SiteCounter,
) {
    let uid = site.next();
    let ok = format!(".Lchkcast{}", uid);
    let bad = format!(".Lchksitec{}", uid);
    // The original, for the comparison and for the message.
    e.line(&format!("mov x11, {}", A));
    e.line(&format!("mov x13, {}", A));
    // Narrow to `to`, then widen BACK the way `from` reads it: anything
    // the conversion lost shows up as a difference against the original.
    extend_to(e, A, A, to);
    if from.bits() > to.bits() {
        extend_to(e, A, A, from);
    }
    e.line(&format!("cmp {}, x11", A));
    e.line(&format!("b.eq {}", ok));
    e.raw(&format!("{}:", bad));
    trampoline_jump(e, TRAMPOLINE, PANIC_CAST, msg, "x11", "x13", !from.signed());
    e.raw(&format!("{}:", ok));
    // Nothing was lost — but the value in `x9` was widened back to
    // `from`'s width for the comparison. Cut it to `to` once more, so the
    // caller's `store_dst` sees exactly what the unchecked cast produces.
    e.line(&format!("mov {}, x11", A));
    extend_to(e, A, A, to);
}

/// Emits `+% -% *%` (wrap) and `+| -| *|` (saturate). Never checked, in
/// any build level. Precondition and result register as above.
pub(crate) fn emit_wrap_sat(
    e: &mut Emitter,
    kind: crate::fir::WrapSatKind,
    op: BinOp,
    ty: FTy,
    site: &mut SiteCounter,
) -> Result<(), String> {
    let bits = ty.bits();
    let wide = bits.max(32);
    if kind == crate::fir::WrapSatKind::Wrap {
        // Wrapping IS what two's complement arithmetic does; the store
        // narrows to the type's width exactly as for the unchecked path.
        let (aw, bw) = (rw(A, wide), rw(B, wide));
        match op {
            BinOp::Add => e.line(&format!("add {}, {}, {}", aw, aw, bw)),
            BinOp::Sub => e.line(&format!("sub {}, {}, {}", aw, aw, bw)),
            BinOp::Mul => e.line(&format!("mul {}, {}, {}", aw, aw, bw)),
            _ => return Err("internal error: wrap/sat only defined for + - *".to_string()),
        }
        return Ok(());
    }
    let uid = site.next();
    let clamp = format!(".Lsatclamp{}", uid);
    let done = format!(".Lsatdone{}", uid);
    // The two originals decide WHICH bound was crossed.
    e.line(&format!("mov x11, {}", A));
    e.line(&format!("mov x13, {}", B));
    let (min_lit, max_lit): (i64, i64) = match ty {
        FTy::I8 => (i8::MIN as i64, i8::MAX as i64),
        FTy::I16 => (i16::MIN as i64, i16::MAX as i64),
        FTy::I32 => (i32::MIN as i64, i32::MAX as i64),
        FTy::I64 => (i64::MIN, i64::MAX),
        FTy::U8 => (0, u8::MAX as i64),
        FTy::U16 => (0, u16::MAX as i64),
        FTy::U32 => (0, u32::MAX as i64),
        _ => (0, -1), // u64::MAX as a bit pattern
    };
    if bits >= 32 {
        let (aw, bw) = (rw(A, bits), rw(B, bits));
        match op {
            BinOp::Add => e.line(&format!("adds {}, {}, {}", aw, aw, bw)),
            BinOp::Sub => e.line(&format!("subs {}, {}, {}", aw, aw, bw)),
            BinOp::Mul if bits == 32 => {
                e.line(&format!("mul {}, {}, {}", A, A, B));
                fits_or(e, ty, &clamp);
                e.line(&format!("b {}", done));
                clamp_arm(e, &clamp, op, ty, min_lit, max_lit);
                e.raw(&format!("{}:", done));
                return Ok(());
            }
            BinOp::Mul => {
                if ty.signed() {
                    e.line(&format!("smulh {}, {}, {}", U, A, B));
                    e.line(&format!("mul {}, {}, {}", A, A, B));
                    e.line(&format!("cmp {}, {}, asr #63", U, A));
                    e.line(&format!("b.ne {}", clamp));
                } else {
                    e.line(&format!("umulh {}, {}, {}", U, A, B));
                    e.line(&format!("mul {}, {}, {}", A, A, B));
                    e.line(&format!("cbnz {}, {}", U, clamp));
                }
                e.line(&format!("b {}", done));
                clamp_arm(e, &clamp, op, ty, min_lit, max_lit);
                e.raw(&format!("{}:", done));
                return Ok(());
            }
            _ => return Err("internal error: wrap/sat only defined for + - *".to_string()),
        }
        let cond = if ty.signed() {
            "vs"
        } else if op == BinOp::Sub {
            "cc"
        } else {
            "cs"
        };
        e.line(&format!("b.{} {}", cond, clamp));
    } else {
        let (aw, bw) = (wn(A), wn(B));
        match op {
            BinOp::Add => e.line(&format!("add {}, {}, {}", aw, aw, bw)),
            BinOp::Sub => e.line(&format!("sub {}, {}, {}", aw, aw, bw)),
            BinOp::Mul => e.line(&format!("mul {}, {}, {}", aw, aw, bw)),
            _ => return Err("internal error: wrap/sat only defined for + - *".to_string()),
        }
        e.line(&format!("sxtw {}, {}", A, wn(A)));
        fits_or(e, ty, &clamp);
    }
    e.line(&format!("b {}", done));
    clamp_arm(e, &clamp, op, ty, min_lit, max_lit);
    e.raw(&format!("{}:", done));
    Ok(())
}

/// Branches to `clamp` when the value in `x9` does not fit `ty`.
fn fits_or(e: &mut Emitter, ty: FTy, clamp: &str) {
    if ty.bits() >= 64 {
        return;
    }
    extend_to(e, T, A, ty);
    e.line(&format!("cmp {}, {}", A, T));
    e.line(&format!("b.ne {}", clamp));
}

/// The saturating arm: which of the two bounds the result is clamped to.
fn clamp_arm(e: &mut Emitter, clamp: &str, op: BinOp, ty: FTy, min_lit: i64, max_lit: i64) {
    e.raw(&format!("{}:", clamp));
    if !ty.signed() {
        // Unsigned: `+`/`*` overflow means too big, `-` means below zero.
        let v = if op == BinOp::Sub { min_lit } else { max_lit };
        crate::codegen_a64::imm_into(e, A, v);
        return;
    }
    // Signed: the sign of one original operand (Add), of the second one
    // (Sub) or of the two XORed (Mul) says which end was crossed — the
    // same three rules the x86 side uses, with `csel` where x86 has
    // `cmovl`.
    crate::codegen_a64::imm_into(e, T, max_lit);
    crate::codegen_a64::imm_into(e, U, min_lit);
    match op {
        BinOp::Add => e.line("cmp x11, #0"),
        BinOp::Sub => {
            // a - b out of range: b negative means the true difference was
            // ABOVE MAX, b positive means below MIN — the opposite way
            // round from Add, so the two bounds are swapped instead of the
            // comparison.
            e.line("cmp x13, #0");
            e.line(&format!("csel {}, {}, {}, lt", A, T, U));
            return;
        }
        BinOp::Mul => {
            e.line(&format!("eor {}, x11, x13", A));
            e.line(&format!("cmp {}, #0", A));
        }
        _ => unreachable!("guarded by the caller"),
    }
    e.line(&format!("csel {}, {}, {}, lt", A, U, T));
}

/// **ROUND 89** — the checked ARRAY INDEX on aarch64 (SPEC §13, `L9`).
///
/// Precondition: `x9` = the index, zero extended to 64 bits. The same two
/// instructions the x86 side needs when nothing is wrong: one `cmp` and one
/// not-taken `b.lo` (unsigned "below"). `len` is a compile time number and
/// goes into `x10` through the backend's own immediate builder, which
/// already knows how to make a 64-bit constant out of `movz`/`movk`.
/// r724: run-time length variant; index in `A`, length in `B`.
pub(crate) fn emit_checked_idx_v(e: &mut Emitter, msg: &str, site: &mut SiteCounter) {
    crate::panic_rt::note_index_site();
    let uid = site.next();
    let ok = format!(".Lchkidx{}", uid);
    e.line(&format!("cmp {}, {}", A, B));
    e.line(&format!("b.lo {}", ok));
    trampoline_jump(e, TRAMPOLINE_INDEX, PANIC_INDEX, msg, A, B, true);
    e.raw(&format!("{}:", ok));
}

pub(crate) fn emit_checked_idx(e: &mut Emitter, len: u64, msg: &str, site: &mut SiteCounter) {
    crate::panic_rt::note_index_site();
    let uid = site.next();
    let ok = format!(".Lchkidx{}", uid);
    crate::codegen_a64::imm_into(e, B, len as i64);
    e.line(&format!("cmp {}, {}", A, B));
    e.line(&format!("b.lo {}", ok));
    trampoline_jump(e, TRAMPOLINE_INDEX, PANIC_INDEX, msg, A, B, true);
    e.raw(&format!("{}:", ok));
}
