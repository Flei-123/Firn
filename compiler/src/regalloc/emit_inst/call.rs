// SPDX-License-Identifier: MPL-2.0
//! Direct calls, calls through a pointer and system calls.

use super::*;

/// Places all arguments. Returns the argument registers per position and the
/// bytes of stack that `finish_call` has to give back.
fn emit_call_args(e: &mut Emitter, ra: &Ra, args: &[Val]) -> (Vec<Option<&'static str>>, u64) {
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
                e.line(&format!("movsd qword ptr [rsp+{}], xmm0", k * 8));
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
    (spot, space)
}

fn finish_call(e: &mut Emitter, ra: &Ra, i: &Inst, space: u64) {
    let ty = i.ty;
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

pub(super) fn emit_call(e: &mut Emitter, ra: &Ra, i: &Inst, name: &str, args: &[Val]) -> Result<(), String> {
    let (spot, space) = emit_call_args(e, ra, args);
    let used_regs: Vec<&str> = spot.iter().flatten().copied().filter(|r| !is_xmm(r)).collect();
    e.line(&format!("call {} #{}", label(name), if used_regs.is_empty() { "-".to_string() } else { used_regs.join(",") }));
    finish_call(e, ra, i, space);
    Ok(())
}

// Dynamic dispatch (iface.rs, round 46). Word for word like the `call`
// above, only the target sits in a register instead of in a
// symbol. The target is loaded LAST, namely into `rax`: `rax` is never
// the home of a value (see the head of this file) and no argument
// register — so the load can destroy neither an argument already set
// nor the target itself.
pub(super) fn emit_call_indirect(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    target: &Val,
    args: &[Val],
) -> Result<(), String> {
    // ROUND CALLI-FLOAT: like `Op::Call` above in EVERY respect --
    // floating point arguments in xmm0-xmm7 (counted on their own),
    // the rest on the stack, and a floating point RESULT from xmm0.
    // This arm used to count positions only and always took `rax`
    // as the result: a call through a function value that returned
    // `f64` (fui textbuf `meas`) came back as garbage in the
    // optimised build, and its float arguments went to integer
    // registers. The base path (codegen_x86.rs) was right all along;
    // `--no-opt` hid the bug.
    let (_, space) = emit_call_args(e, ra, args);
    // the target LAST, into `rax`: never the home of a value and no
    // argument register
    let target_home = ra.opnd(*target);
    if INDIRECT_CALL_HOMES.contains(&target_home.as_str()) {
        e.line(&format!("call {}", target_home));
    } else {
        ra.load_full(e, "rax", *target);
        e.line("call rax");
    }
    finish_call(e, ra, i, space);
    Ok(())
}

pub(super) fn emit_syscall(e: &mut Emitter, ra: &Ra, i: &Inst, args: &[Val]) -> Result<(), String> {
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
    Ok(())
}
