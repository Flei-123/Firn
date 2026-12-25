// SPDX-License-Identifier: MPL-2.0
//! **Round 72** — checked arithmetic: the panic path (SPEC §13, `L9`).
//!
//! `release-safe` promised to CHECK integer arithmetic and did not: the
//! build level existed, `+ - *` never aborted on overflow in it. This file
//! is the missing half — everything a checked operation needs once the
//! overflow flag is set, wherever `codegen_x86.rs`/`regalloc.rs` decide to
//! test it (both backends call [`emit_checked_bin`]/[`emit_checked_div`]/
//! [`emit_checked_cast`] with the operands already sitting in known
//! registers; the trampoline itself is written ONCE per object file by
//! [`rodata_asm`]/[`trampoline_asm`]).
//!
//! ## Shape
//!
//! One shared out-of-line trampoline per object file, [`TRAMPOLINE`]. A
//! checked instruction that finds itself out of range jumps there with:
//!   * `rdi` = address of the record of this site (`panic_table.rs`: file,
//!     line, column, words, how to read the two values),
//!   * `rdx` = the first operand's value (sign extended to 64 bits),
//!   * `rcx` = the second operand's value -- for a checked cast (`as`)
//!     there IS only one value, so `rcx` carries the same one again. The
//!     message text never mentions "b=" for a cast (`lower.rs::cast_msg`);
//!     the repeated number in the printed "(a=N b=N)" is redundant, not wrong.
//!
//! Everything constant about a site lives in the record and not in
//! instructions: a program has thousands of sites and one trampoline.
//!
//! Two very different endings, decided once by `prof::is_kernel()`:
//!
//! * **`app`** — there is a runtime (`write`, `exit_group`): the trampoline
//!   puts `<message> (a=<N> b=<M>)\n` together on the stack, writes it to
//!   file descriptor 2 and calls
//!   `exit_group(101)`. No allocation, no `std.*` — this has to run inside
//!   a plain `app` program that imports nothing at all.
//! * **`kernel`** — there is neither. SPEC §2's own table already promises
//!   *"Panic on an out-of-range index: calls `osum_panic`, configurable"*
//!   for the one runtime panic that already existed on paper (bounds
//!   checks, not yet built). Checked arithmetic is the very same shape of
//!   problem and gets the same answer: the trampoline hands off to an
//!   EXTERNAL symbol `osum_panic(msg_ptr, msg_len, a, b, code)` that the
//!   kernel must define itself — the freestanding profile has no `write`,
//!   no `exit`, and this file cannot invent an ending on its own behalf.
//!   Leaving it undefined is a **link error**, not a quiet no-op: `ld`
//!   refuses the image, which is the whole point.
//!
//! `code` distinguishes the panic kinds for a kernel that wants to log or
//! recover differently (`PANIC_ADD` .. `PANIC_CAST` below); an `app`
//! program never sees the number, only the text.
//!
//! ## Where the two operand values come from — ROUND 90
//!
//! The message names both operands, so the failure arm needs them after the
//! instruction has already overwritten `rax` (and, for `mul`, `rdx`).
//! Round 72 solved that by rescuing them on the STACK: `push rax` / `push
//! rcx` before the operation, `add rsp, 16` in the success case, `pop` in
//! the failure case. It works, and it costs two memory writes and a stack
//! adjustment ON THE PATH THAT NEVER FAILS — plus the `jmp` over the
//! failure arm, which sat inline in the instruction stream. Four
//! instructions of overhead per arithmetic operation. Measured with
//! `tools/bench90`, the checks cost **1.90x** in the median, `matmul`
//! **7.01x**.
//!
//! Round 90 does not rescue them. It RELOADS them, in the failure arm, from
//! wherever they already live — the caller hands in a `Restore` closure that
//! emits exactly the loads it used to fill `rax`/`rcx` in the first place
//! (`ra.load_ext` on the register path, `load_ext` on the base path). The
//! home of an operand is by definition still intact at the instruction that
//! reads it, and the failure arm is reached only from there.
//!
//! The one thing that had to be paid for it: an operand may no longer live
//! in a register the instruction itself destroys. For the one-operand `mul`
//! that is `rdx`, and `regalloc.rs::op_pins` now pins the operands of the
//! checked operations for exactly that reason. It costs at most one register
//! at one instruction; the stack traffic it replaces was paid every
//! iteration.
//!
//! And the whole failure arm now goes into `Emitter::cold`, behind the
//! function. The hot path of a checked operation is the operation and ONE
//! forward conditional branch that is not taken.

use std::cell::{Cell, RefCell};

use crate::codegen_x86::Emitter;
use crate::fir::{BinOp, FTy};
use crate::panic_table::intern;

/// Resets the interning table — only between compilations of the SAME
/// process (module tests, `--package`).
pub fn reset() {
    crate::panic_table::reset();
    INDEX_USED.with(|c| c.set(false));
    HANDLER.with(|h| *h.borrow_mut() = None);
}

/// Takes the "a bounds check was emitted" note of the current function.
pub(crate) fn take_index_used() -> bool {
    INDEX_USED.with(|c| c.replace(false))
}

/// Panic kind codes handed to `osum_panic` under `profile kernel`. Stable
/// numbers (part of the ABI a kernel author codes against), not FIR-facing.
pub const PANIC_ADD: u64 = 1;
pub const PANIC_SUB: u64 = 2;
pub const PANIC_MUL: u64 = 3;
pub const PANIC_DIV0: u64 = 4;
pub const PANIC_DIV_OVERFLOW: u64 = 5;
pub const PANIC_CAST: u64 = 6;
/// **ROUND 89** — an array index outside `0 .. len` (SPEC §13, `L9`).
pub const PANIC_INDEX: u64 = 7;

/// Label of the shared trampoline.
pub const TRAMPOLINE: &str = ".Lpanic_arith";
/// **ROUND 89** — the second entry point of the trampoline. Identical to
/// [`TRAMPOLINE`] except for two literal words: it prints
/// `(index=<N> len=<M>)` where the arithmetic one prints `(a=<N> b=<M>)`.
/// The alternative was to hand `a` and `b` to the reader of a bounds panic
/// and let them guess which is which, which is not an alternative.
pub const TRAMPOLINE_INDEX: &str = ".Lpanic_index";
/// External symbol a `profile kernel` program must define itself.
pub const OSUM_PANIC: &str = "osum_panic";

thread_local! {
    /// Does this object file contain a bounds check at all? Only then is
    /// the second entry point written out — a program without one pays
    /// nothing for it, the same rule `any_registered` already follows.
    static INDEX_USED: Cell<bool> = const { Cell::new(false) };
    /// **ROUND 89** — the function marked `#[panic_handler]`, if the
    /// program has one (its name AFTER module mangling, i.e. the symbol
    /// the code generator emits it under).
    static HANDLER: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Notes that a bounds check has been emitted (`emit_checked_idx`, and its
/// aarch64 twin).
pub(crate) fn note_index_site() {
    INDEX_USED.with(|c| c.set(true));
}

pub fn index_used() -> bool {
    INDEX_USED.with(|c| c.get())
}

/// **ROUND 89** — registers the `#[panic_handler]` of this compilation
/// (`sema.rs::check_attrs`). `None` clears it.
pub fn set_handler(name: Option<String>) {
    HANDLER.with(|h| *h.borrow_mut() = name);
}

pub fn handler() -> Option<String> {
    HANDLER.with(|h| h.borrow().clone())
}

/// The five arguments a `#[panic_handler]` takes, in Firn spelling. Kept
/// here and nowhere else so the type check (`sema.rs`) and the code that
/// calls it (the trampoline below) cannot drift apart.
pub const HANDLER_SIG: &str = "fn(msg: *u8, len: u64, a: i64, b: i64, code: u64)";

/// The words around the two values, `WORDS[k]` opening and `WORDS[k + 1]`
/// between them; the entry points hand `k` to the shared formatter.
const WORDS: [&str; 8] = [" (a=", " b=", " (index=", " len=", "  at ", " (", "  ... ", " frames omitted\n"];

/// The fixed words at the start of the string pool. The last four belong to the
/// stack printer (`panic_stack/README.md`), which names them by these positions.
pub(crate) fn words(stack: bool) -> &'static [&'static str] {
    &WORDS[..if stack { 8 } else { 4 }]
}

/// `(entry label, position of its words in WORDS)`.
pub(crate) fn entries() -> &'static [(&'static str, usize)] {
    const ALL: &[(&str, usize)] = &[(TRAMPOLINE, 0), (TRAMPOLINE_INDEX, 2)];
    &ALL[..if index_used() { 2 } else { 1 }]
}

/// **ROUND WINDOWS.** The one line of this file that is not the same on
/// both operating systems. On Linux a runtime that has to write a message
/// and stop uses the instruction; on Windows there is no kernel under it,
/// so the same register set goes to the stub (`win.rs::sysstub_asm`) and
/// from there into the seam.
fn sys_instruction() -> String {
    if crate::target::windows() {
        crate::win::note_sysstub();
        return format!("    call {}\n", crate::win::SYSSTUB);
    }
    "    syscall\n".to_string()
}

/// The shared out-of-line trampoline, written ONCE per object file
/// (`codegen_x86.rs::emit`, only when a site is registered).
///
/// Calling convention on entry: `rdi`=record, `rdx`=a, `rcx`=b. It never
/// returns, so it uses every register it likes.
pub fn trampoline_asm(stack: bool) -> String {
    match crate::panic_table::layout() {
        crate::panic_table::Layout::Whole => foreign_ending_asm(),
        crate::panic_table::Layout::Parts => hosted_ending_asm(stack),
    }
}

/// The unwinder, shared with firnc1 (`compiler/src/panic_stack/README.md`).
const STACK_PRINTER: &str = include_str!("../../lib/firnc1/panicstack_x86.s");

/// The trampoline is entered by a `call` when a stack is printed: these keep
/// the return address (the site) and the frame pointer across the formatter.
const KEEP_SITE: &str = "    mov qword ptr [rsp+ROOM], r9\n    mov qword ptr [rsp+ROOM+8], r8\n";
const WALK_SITE: &str = "    mov rax, qword ptr [rsp+ROOM]
    mov rsi, qword ptr [rax]
    lea rdi, [rax+8]
    mov rdx, qword ptr [rsp+ROOM+8]
    call .Lstk_walk
";

/// ROUND 89: the program brought its own ending: a `#[panic_handler]`, or in
/// a kernel without one the external symbol `osum_panic` (an undefined
/// reference at link time is the honest outcome when nobody defines it).
/// `rdi, rsi, rdx, rcx, r8` is the System V order of `HANDLER_SIG`; `r9`
/// carries the signedness for handlers written in assembly.
fn foreign_ending_asm() -> String {
    let callee = handler().map_or(OSUM_PANIC.to_string(), |h| crate::codegen_x86::label(&h));
    let mut s = String::new();
    for (label, _) in entries() {
        s.push_str(&format!("{}:\n", label));
        s.push_str("    mov esi, dword ptr [rdi+4]\n");
        s.push_str("    mov r8d, dword ptr [rdi+8]\n");
        s.push_str("    mov r9d, dword ptr [rdi+12]\n");
        s.push_str("    mov eax, dword ptr [rdi]\n");
        s.push_str(&format!("    lea rdi, [rip + {}]\n", crate::panic_table::TEXTS));
        s.push_str("    add rdi, rax\n");
        s.push_str(&format!("    call {}\n", callee));
        // A handler is not supposed to come back. Running into whatever
        // comes next in .text would be silently wrong.
        s.push_str(&if crate::prof::is_kernel() { "    ud2\n".to_string() } else { exit_asm() });
    }
    s
}

/// `ROOM` and `ROOM+n` become numbers: the assemblers take no sums.
fn resolve_room(asm: &str, room: usize) -> String {
    asm.replace("ROOM+16", &(room + 16).to_string())
        .replace("ROOM+8", &(room + 8).to_string())
        .replace("ROOM", &room.to_string())
}

fn exit_asm() -> String {
    format!("    mov rax, 231\n    mov rdi, 101\n{}    hlt\n", sys_instruction())
}

/// `app`: builds `<message> (a=<N> b=<M>)\n` on the stack, writes it with one
/// `write(2)` and calls `exit_group(101)`. No malloc, no std.* -- it must work
/// even in a program that imports nothing at all.
///
/// `rbx` = write position, `r12` = record, `r13`/`r14` = the two values,
/// `r15` = 1 when they are unsigned, `ebp` = string id of the opening words.
fn hosted_ending_asm(stack: bool) -> String {
    let mut s = String::new();
    for (label, words) in entries() {
        s.push_str(&format!("{}:\n", label));
        if stack {
            s.push_str("    mov r8, rbp\n");
        }
        s.push_str(&format!("    mov ebp, {}\n", words));
        if index_used() && *label == TRAMPOLINE {
            s.push_str("    jmp .Lpanic_print\n");
        }
    }
    let room = crate::panic_table::buffer_size();
    let formatter = if stack {
        FORMATTER
            .replacen("    sub rsp, ROOM\n", "    mov r9, rsp\n    sub rsp, ROOM+16\n", 1)
            .replacen("    and rsp, -16\n", &format!("    and rsp, -16\n{}", KEEP_SITE), 1)
    } else {
        FORMATTER.to_string()
    };
    s.push_str(&resolve_room(&formatter, room));
    s.push_str(&sys_instruction());
    if stack {
        s.push_str(&resolve_room(WALK_SITE, room));
    }
    s.push_str(&exit_asm());
    if stack {
        s.push_str(&STACK_PRINTER.replace("    syscall\n", &sys_instruction()));
    }
    s.push_str(&APPENDERS.replace("STRINGS", crate::panic_table::STRINGS).replace("TEXTS", crate::panic_table::TEXTS));
    s
}

const FORMATTER: &str = "\
.Lpanic_print:
    mov r12, rdi
    mov r13, rdx
    mov r14, rcx
    movzx r15d, word ptr [r12+10]
    sub rsp, ROOM
    and rsp, -16
    mov rbx, rsp
    movzx eax, word ptr [r12+8]
    call .Lpanic_text
    mov eax, dword ptr [r12]
    test eax, eax
    jz .Lpanic_values
    movzx eax, word ptr [r12+6]
    call .Lpanic_text
    mov eax, dword ptr [r12]
    call .Lpanic_colon_dec
    movzx eax, word ptr [r12+4]
    call .Lpanic_colon_dec
.Lpanic_values:
    mov eax, ebp
    call .Lpanic_text
    mov rax, r13
    call .Lpanic_i64_dec
    lea eax, [rbp+1]
    call .Lpanic_text
    mov rax, r14
    call .Lpanic_i64_dec
    mov byte ptr [rbx], 41
    mov byte ptr [rbx+1], 10
    add rbx, 2
    mov rax, 1
    mov rdi, 2
    mov rsi, rsp
    mov rdx, rbx
    sub rdx, rsp
";

/// `.Lpanic_text`: appends the shared text number `eax`.
///
/// `.Lpanic_i64_dec`: appends the decimal text of `rax`. Two's complement
/// makes `neg` on `i64::MIN` produce the right MAGNITUDE as an unsigned bit
/// pattern, so the unsigned `div` is correct for that value too. An UNSIGNED
/// type never negates: its bit pattern IS the number.
const APPENDERS: &str = "\
.Lpanic_text:
    lea rsi, [rip + STRINGS]
    mov ecx, dword ptr [rsi+rax*8+4]
    mov eax, dword ptr [rsi+rax*8]
    lea rsi, [rip + TEXTS]
    add rsi, rax
    mov rdi, rbx
    rep movsb
    mov rbx, rdi
    ret
.Lpanic_colon_dec:
    mov byte ptr [rbx], 58
    inc rbx
.Lpanic_i64_dec:
    test r15, r15
    jnz .Lpanic_dec_nonneg
    test rax, rax
    jns .Lpanic_dec_nonneg
    mov byte ptr [rbx], 45
    inc rbx
    neg rax
.Lpanic_dec_nonneg:
    mov r8, rbx
    mov rcx, 10
.Lpanic_dec_loop:
    xor edx, edx
    div rcx
    add rdx, 48
    mov byte ptr [rbx], dl
    inc rbx
    test rax, rax
    jnz .Lpanic_dec_loop
    mov rcx, rbx
    dec rcx
.Lpanic_dec_revloop:
    cmp r8, rcx
    jge .Lpanic_dec_done
    mov al, byte ptr [r8]
    mov dl, byte ptr [rcx]
    mov byte ptr [r8], dl
    mov byte ptr [rcx], al
    inc r8
    dec rcx
    jmp .Lpanic_dec_revloop
.Lpanic_dec_done:
    ret
";

// --------------------------------------------------------- shared codegen ---
//
// Both backends (`codegen_x86.rs`'s plain one and `regalloc.rs`'s allocator
// aware one) reach the exact same instructions through the three functions
// below — checked arithmetic gets no separate "fast" and "careful" path,
// there is only one correct way to test the flag. What differs between the
// backends is only how the two OPERANDS get into `rax`/`rcx` beforehand
// (their APIs for that are not the same); these functions assume the values
// are there already, sign/zero extended to 64 bits — exactly what
// `load_ext(.., 64)` already produces in both backends.
//
// `site` is a small counter the caller owns (one per function; both
// backends keep their own) so that two checked operations in the same
// function get two distinct label pairs.
//
// BUG FOUND while writing docs/ROUND72.md, fixed in this same round: the
// counter alone was NOT enough. Two DIFFERENT functions each start their
// own `SiteCounter` at 0 (by design, see above) -- but the labels built
// from just that number (`.Lchksite0`, `.Lchkok0`, ...) collided the
// moment a program had two functions that BOTH used checked arithmetic:
// `as` (GNU assembler) rejects the file outright ("symbol already
// defined"), which `test.sh` would have caught immediately had a single
// one of its 143 test programs happened to declare more than one function
// with `+ - *` in it. `block_label`/`label` already fold the FUNCTION name
// into every OTHER label this compiler emits (`.Lmain__bb0`, `main:`); the
// checked-site labels were the one place that forgot to.

/// A monotonically increasing counter, reset once per function, so that
/// every checked site in that function gets its own label pair. Carries
/// the function's own name so the labels it hands out are unique ACROSS
/// functions too, not only within one.
#[derive(Default)]
pub(crate) struct SiteCounter {
    fn_name: String,
    next_id: u64,
}

impl SiteCounter {
    pub(crate) fn new(fn_name: &str) -> SiteCounter {
        // ROUND 58's own rule, missed when this struct was written (found
        // compiling `tests/875_closure_callback.fi`): a generated closure
        // name carries a `#` (`codegen_x86.rs::block_label` already turns
        // it into a `.` for exactly this reason) -- `#` is a COMMENT
        // character to the GNU assembler, so a label built straight from
        // the function name truncated itself at the first one and `as`
        // rejected what was left as an unknown pseudo-op.
        SiteCounter { fn_name: crate::modules::asm_name(fn_name), next_id: 0 }
    }

    /// A fresh label suffix, unique both within this function (the
    /// counter) and across every other function in the same object file
    /// (the name folded in) -- `.Lchksite{suffix}` / `.Lchkok{suffix}`
    /// never collide with another function's the way a bare number did.
    pub(crate) fn next(&mut self) -> String {
        let v = self.next_id;
        self.next_id += 1;
        format!("{}_{}", self.fn_name, v)
    }
}

/// Jumps into the shared trampoline at `entry` with the calling convention it
/// expects. `code` is one of the `PANIC_*` constants; `a_reg`/`b_reg` hold
/// the two original (64-bit sign extended) operand values.
fn emit_trampoline_jump(e: &mut Emitter, entry: &str, code: u64, msg: &str, a_reg: &str, b_reg: &str, unsigned: bool) {
    if a_reg != "rdx" {
        e.line(&format!("mov rdx, {}", a_reg));
    }
    if b_reg != "rcx" {
        e.line(&format!("mov rcx, {}", b_reg));
    }
    e.line(&format!("lea rdi, [rip + {}]", intern(msg, code, unsigned)));
    e.line(&format!("jmp {}", entry));
}

fn panic_code_of(op: BinOp) -> u64 {
    match op {
        BinOp::Add => PANIC_ADD,
        BinOp::Sub => PANIC_SUB,
        BinOp::Mul => PANIC_MUL,
        _ => unreachable!("panic_code_of only ever sees Add/Sub/Mul"),
    }
}

/// Register name at width `bits` for `rax`/`rcx` — its OWN tiny table
/// rather than reusing either backend's (`codegen_x86::reg` is private to
/// its file, `regalloc::rn` returns an owned `String` instead of a
/// `&'static str`).
fn narrow(name: &str, bits: u32) -> &'static str {
    match (name, bits) {
        ("rax", 8) => "al",
        ("rax", 16) => "ax",
        ("rax", 32) => "eax",
        ("rax", _) => "rax",
        ("rcx", 8) => "cl",
        ("rcx", 16) => "cx",
        ("rcx", 32) => "ecx",
        (_, _) => "rcx",
    }
}

/// Emits `+ - *`, CHECKED (SPEC §13, `L9`). Precondition: `rax`=a, `rcx`=b,
/// both already sign/zero extended to `ty`'s own signedness at 64 bits.
/// Computes at `ty`'s OWN bit width, so the CPU's overflow/carry flag means
/// what `ty` means — a value that only fits into 8 or 16 bits is caught
/// even though the registers underneath are wider, which is why this does
/// NOT reuse the "compute at 32/64 bits regardless, narrow the result on
/// store" shortcut the unchecked `Op::Bin` path takes.
///
/// Leaves the result in `rax` (the caller's `store_dst` narrows it exactly
/// as for `Op::Bin`).
pub(crate) fn emit_checked_bin(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    msg: &str,
    site: &mut SiteCounter,
    restore: &dyn Fn(&mut Emitter),
) {
    let bits = ty.bits();
    let uid = site.next();
    match op {
        BinOp::Add => e.line(&format!("add {}, {}", narrow("rax", bits), narrow("rcx", bits))),
        BinOp::Sub => e.line(&format!("sub {}, {}", narrow("rax", bits), narrow("rcx", bits))),
        // `imul r, r/m` (the two operand form) exists for 16, 32 and 64
        // bits ONLY -- `imul al, cl` is not an instruction, and `as`
        // rejected the whole file the first time a program multiplied two
        // `i8` under a checked build level (round 72 shipped that way; no
        // test happened to do it). The ONE operand form is the 8 bit
        // answer: `imul cl` computes ax = al * cl and sets OF exactly when
        // the product does not fit back into al -- which is the question
        // being asked.
        BinOp::Mul if ty.signed() && bits == 8 => e.line("imul cl"),
        BinOp::Mul if ty.signed() => {
            e.line(&format!("imul {}, {}", narrow("rax", bits), narrow("rcx", bits)))
        }
        // one-operand `mul`: rdx:rax (or the dx:ax / high:low split at
        // narrower widths, still addressed through eax/ax/al) is the full
        // product; CF=OF=1 exactly when the upper half is not all zero
        // bits — precisely unsigned overflow.
        BinOp::Mul => e.line(&format!("mul {}", narrow("rcx", bits))),
        _ => unreachable!("emit_checked_bin only ever sees Add/Sub/Mul"),
    }
    // `add`/`sub` set OF for the SIGNED interpretation only; an unsigned
    // type that overflows its width sets CF instead (OF can even stay
    // clear, as `200u8 + 100u8` shows -- as i8 that sum fits). `imul`'s
    // one-operand `mul` form sets CF=OF together for unsigned overflow, so
    // testing CF for every unsigned op (not just Mul) is correct across
    // the board; signed stays on OF, its own meaning of "out of range".
    //
    // ROUND 90: this is the WHOLE hot path now. One forward conditional
    // branch, not taken, into the cold half of the function.
    emit_check_branch(e, op, ty, overflow_condition(ty), msg, uid, restore);
}

/// ROUND 90 — the branch and the out-of-line arm of a checked `+ - *`, on
/// its own so that `regalloc.rs::checked_direct` can use exactly the same
/// ending after computing the operation its own way.
pub(crate) fn emit_checked_tail(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    condition: &str,
    msg: &str,
    site: &mut SiteCounter,
    restore: &dyn Fn(&mut Emitter),
) {
    let uid = site.next();
    emit_check_branch(e, op, ty, condition, msg, uid, restore);
}

/// The jump condition that tells an overflow of `ty` right behind the operation itself.
pub(crate) fn overflow_condition(ty: FTy) -> &'static str {
    if ty.signed() {
        "o"
    } else {
        "c"
    }
}

fn emit_check_branch(
    e: &mut Emitter,
    op: BinOp,
    ty: FTy,
    condition: &str,
    msg: &str,
    uid: String,
    restore: &dyn Fn(&mut Emitter),
) {
    let site_label = format!(".Lchksite{}", uid);
    e.line(&format!("j{} {}", condition, site_label));
    e.cold_raw(&format!("{}:", site_label));
    // ROUND 94: the panic arm is the code of the same source line as the
    // operation it belongs to -- it only stands behind the `ret`.
    e.cold_loc_here();
    let mut cold = std::mem::take(&mut e.cold);
    // The failure arm reloads the two originals instead of finding them on
    // the stack. `restore` writes into `e.out`, so it is caught and moved
    // over -- that keeps every caller's loading code (and only its loading
    // code) usable here without a second implementation of it.
    let mut tmp = Emitter::default();
    restore(&mut tmp);
    cold.push_str(&tmp.out);
    e.cold = cold;
    let mut arm = Emitter::default();
    emit_trampoline_jump(&mut arm, TRAMPOLINE, panic_code_of(op), msg, "rdx", "rcx", !ty.signed());
    e.cold.push_str(&arm.out);
}

/// Emits `/` and `%`, CHECKED (SPEC §13, `L9`): division by zero, and for
/// SIGNED types the `MIN / -1` (`MIN % -1`) special case that would
/// otherwise raise `SIGFPE` with no message of our own at all. Precondition:
/// `rax`=a, `rcx`=b, both sign/zero extended to 64 bits (the caller loads
/// them exactly once here, unlike the unchecked `BinOp::Div`/`Rem` path
/// which loads straight into the computing width — the check needs the
/// ORIGINAL 64-bit values available for the message even after `cqo`/`cdq`
/// destroy `rdx`).
pub(crate) fn emit_checked_div(
    e: &mut Emitter,
    _op: BinOp,
    ty: FTy,
    msg_zero: &str,
    msg_range: &str,
    site: &mut SiteCounter,
    restore: &dyn Fn(&mut Emitter),
) {
    let bits = ty.bits().max(32);
    let wide = ty.bits() > 32;
    let uid = site.next();
    let site_zero = format!(".Lchksitez{}", uid);
    let site_range = format!(".Lchksiter{}", uid);
    // ROUND 90: no rescue on the stack. Both failure arms reload.
    let cold_arm = |e: &mut Emitter, lbl: &str, code: u64, msg: &str, unsigned: bool| {
        e.cold_raw(&format!("{}:", lbl));
        e.cold_loc_here();
        let mut tmp = Emitter::default();
        restore(&mut tmp);
        emit_trampoline_jump(&mut tmp, TRAMPOLINE, code, msg, "rdx", "rcx", unsigned);
        let arm = tmp.out;
        e.cold.push_str(&arm);
    };
    e.line(&format!("test {}, {}", narrow("rcx", bits), narrow("rcx", bits)));
    e.line(&format!("jz {}", site_zero));
    cold_arm(e, &site_zero, PANIC_DIV0, msg_zero, !ty.signed());
    if ty.signed() {
        // MIN / -1: two compares with a shared "definitely fine" target —
        // either one failing to match already rules the special case out.
        let min_val: i64 = match ty {
            FTy::I8 => i8::MIN as i64,
            FTy::I16 => i16::MIN as i64,
            FTy::I32 => i32::MIN as i64,
            _ => i64::MIN,
        };
        let past_range = format!(".Lchkdivr{}", uid);
        // `cmp r64, imm32` is the only immediate FORM x86-64 has for a
        // 64-bit register compare -- the assembler sign-extends a 32-bit
        // literal, which cannot represent `i64::MIN` at all (found
        // compiling firnc1.fi itself). ROUND 90: `rdx` is no longer free
        // scratch here, because nothing is rescued on the stack any more
        // and an operand may live in it -- `regalloc.rs::inst_clobbers`
        // says `CheckedDiv` claims rdx and `op_pins` keeps the operands out
        // of it, so it IS free, but only because both say so.
        if bits > 32 {
            e.line(&format!("mov rdx, {}", min_val));
            e.line("cmp rax, rdx");
        } else {
            e.line(&format!("cmp {}, {}", narrow("rax", bits), min_val));
        }
        e.line(&format!("jne {}", past_range));
        e.line(&format!("cmp {}, -1", narrow("rcx", bits)));
        e.line(&format!("je {}", site_range));
        e.raw(&format!("{}:", past_range));
        cold_arm(e, &site_range, PANIC_DIV_OVERFLOW, msg_range, false);
    }
    if ty.signed() {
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
}

/// Emits a checked (narrowing only) `as` (SPEC §13, `L9`). Precondition:
/// `rax` holds `src`, sign/zero extended to `from`'s own width at 64 bits.
/// Narrows into `to`'s width, widens the result BACK to `from`'s width
/// (matching `from`'s own signedness, exactly as the value arrived) and
/// compares against the untouched original — any difference means the
/// conversion lost information.
pub(crate) fn emit_checked_cast(
    e: &mut Emitter,
    from: FTy,
    to: FTy,
    msg: &str,
    site: &mut SiteCounter,
    restore: &dyn Fn(&mut Emitter),
) {
    let uid = site.next();
    let site_label = format!(".Lchksitec{}", uid);
    let from_bits = from.bits();
    let to_bits = to.bits();
    // ROUND 90: no `push rax`. The round trip is compared against the
    // original in `rdx` -- which `regalloc.rs` now knows a checked cast
    // claims, and which `op_pins` keeps the source value out of.
    e.line("mov rdx, rax");
    let narrow_to_then_widen_from = |e: &mut Emitter| {
        if to_bits < 64 {
            if to_bits == 32 {
                if to.signed() {
                    e.line("movsxd rax, eax");
                } else {
                    e.line("mov eax, eax");
                }
            } else {
                let ext = if to.signed() { "movsx" } else { "movzx" };
                e.line(&format!("{} rax, {}", ext, narrow("rax", to_bits)));
            }
        }
        if from_bits > to_bits && from_bits < 64 {
            if from_bits == 32 {
                if from.signed() {
                    e.line("movsxd rax, eax");
                } else {
                    e.line("mov eax, eax");
                }
            } else {
                let ext = if from.signed() { "movsx" } else { "movzx" };
                e.line(&format!("{} rax, {}", ext, narrow("rax", from_bits)));
            }
        }
    };
    narrow_to_then_widen_from(e);
    e.line("cmp rax, rdx");
    e.line(&format!("jne {}", site_label));
    // Nothing was lost. `rax` holds the value widened back to `from`'s own
    // width; narrowing it to `to` once more is what the caller's `store_dst`
    // expects, exactly as the unchecked `Op::Cast` path does.
    if to_bits < 64 {
        if to_bits == 32 {
            if to.signed() {
                e.line("movsxd rax, eax");
            } else {
                e.line("mov eax, eax");
            }
        } else {
            let ext = if to.signed() { "movsx" } else { "movzx" };
            e.line(&format!("{} rax, {}", ext, narrow("rax", to_bits)));
        }
    }
    e.cold_raw(&format!("{}:", site_label));
    // ROUND 94: the panic arm is the code of the same source line as the
    // operation it belongs to -- it only stands behind the `ret`.
    e.cold_loc_here();
    let mut tmp = Emitter::default();
    restore(&mut tmp);
    // A cast has ONE value; the message never prints "b=" for it, the
    // repeated number is a harmless redundancy (see the module note).
    emit_trampoline_jump(&mut tmp, TRAMPOLINE, PANIC_CAST, msg, "rdx", "rdx", !from.signed());
    let arm = tmp.out;
    e.cold.push_str(&arm);
}

/// **ROUND 89** — the checked ARRAY INDEX (SPEC §13, `L9`).
///
/// Precondition: `rax` = the index, ZERO extended to 64 bits (an index is a
/// `usize`, so that is what `load_ext` already produces). `len` is a
/// compile time number, so it is materialised here rather than asked for.
///
/// Two instructions when nothing is wrong — `cmp` and a not-taken `jb`.
/// That is the whole run time cost of the promise, and `docs/ROUND89.md`
/// measures what it comes to in a hot loop. The index is left in `rax`
/// untouched; the caller stores it exactly as for an unchecked one.
pub(crate) fn emit_checked_idx(e: &mut Emitter, len: u64, msg: &str, site: &mut SiteCounter) {
    note_index_site();
    let uid = site.next();
    let ok = format!(".Lchkidx{}", uid);
    // TWO instructions on the path that is taken, not three: `cmp r64,
    // imm32` exists, so the length does not have to be materialised in a
    // register first. It is loaded into `rcx` only on the way OUT, where
    // the trampoline wants it and where the cost no longer matters --
    // measured on `bench/firn/bytecount.fi`, which indexes a fixed size
    // table in its innermost loop (docs/ROUND89.md).
    //
    // The assembler sign-extends a 32-bit literal, so a length that does
    // not fit into a positive `imm32` keeps the old two-instruction form.
    let immediate = len < 0x8000_0000;
    if immediate {
        e.line(&format!("cmp rax, {}", len));
    } else {
        e.line(&format!("mov rcx, {}", len));
        e.line("cmp rax, rcx");
    }
    e.line(&format!("jb {}", ok));
    if immediate {
        e.line(&format!("mov rcx, {}", len));
    }
    emit_trampoline_jump(e, TRAMPOLINE_INDEX, PANIC_INDEX, msg, "rax", "rcx", true);
    e.raw(&format!("{}:", ok));
}

/// r724: the checked index with a run-time length. The caller has the index
/// in `rax` and the length in `rcx`; one unsigned compare decides both ends.
pub(crate) fn emit_checked_idx_v(e: &mut Emitter, msg: &str, site: &mut SiteCounter) {
    note_index_site();
    let uid = site.next();
    let ok = format!(".Lchkidx{}", uid);
    e.line("cmp rax, rcx");
    e.line(&format!("jb {}", ok));
    emit_trampoline_jump(e, TRAMPOLINE_INDEX, PANIC_INDEX, msg, "rax", "rcx", true);
    e.raw(&format!("{}:", ok));
}

pub(crate) fn emit_checked_idx_cold(
    e: &mut Emitter,
    idx: &str,
    len: &str,
    msg: &str,
    site: &mut SiteCounter,
    restore: &dyn Fn(&mut Emitter),
) {
    note_index_site();
    let site_label = format!(".Lchksite{}", site.next());
    e.line(&format!("cmp {}, {}", idx, len));
    e.line(&format!("jae {}", site_label));
    e.cold_raw(&format!("{}:", site_label));
    e.cold_loc_here();
    let mut tmp = Emitter::default();
    restore(&mut tmp);
    e.cold.push_str(&tmp.out);
    let mut arm = Emitter::default();
    emit_trampoline_jump(&mut arm, TRAMPOLINE_INDEX, PANIC_INDEX, msg, "rdx", "rcx", true);
    e.cold.push_str(&arm.out);
}
