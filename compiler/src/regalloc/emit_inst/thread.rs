// SPDX-License-Identifier: MPL-2.0
//! Atomics and threads.

use super::*;

// Round 49 (thread.rs). As with the atomic addition, rax/rcx/rdx are
// never the home of a value; on top of that `spawn` uses the system
// call registers and is entered above as call alike, so that no
// interval in a caller-saved register lives across it.
pub(super) fn emit_atomic_cas(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    addr: &Val,
    erw: &Val,
    new: &Val,
) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: atomcas without target")?;
    ra.load_full(e, "rcx", *addr);
    ra.load_full(e, "rdx", *new);
    ra.load_full(e, "rax", *erw);
    crate::thread::cas_sequence(e);
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_thread_spawn(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    arg: &Val,
    stack: &Val,
    ctid: &Val,
) -> Result<(), String> {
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
    Ok(())
}

pub(super) fn emit_thread_self(e: &mut Emitter, ra: &Ra, i: &Inst) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: threadself without target")?;
    if crate::target::windows() {
        crate::thread::self_sequence_windows(e);
    } else {
        crate::thread::self_sequence(e);
    }
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_atomic_add(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val, val: &Val) -> Result<(), String> {
    // Round 47: ONE instruction, with a `lock` prefix. rax and rcx are
    // never the home of a value (neither CALLEE_SAVED nor TEMP_REGS nor
    // ARG_SPARE/DIV_SPARE), which is why this instruction needs no
    // entry in memop_pos/divsel_pos.
    let d = i.dst.ok_or("internal error: atomadd without target")?;
    ra.load_full(e, "rcx", *addr);
    ra.load_full(e, "rax", *val);
    e.line("lock xadd qword ptr [rcx], rax");
    ra.store_dst(e, d, "rax");
    Ok(())
}
