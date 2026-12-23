// SPDX-License-Identifier: MPL-2.0
//! Per-instruction emission: the dispatch over `Op`; the arms live in the submodules.

use super::*;

mod call;
mod checked;
mod float;
mod integer;
mod memory;
mod symbol;
mod thread;
mod vector;

use call::*;
use checked::*;
use float::*;
use integer::*;
use memory::*;
use symbol::*;
use thread::*;
use vector::*;

pub(super) fn emit_inst(
    e: &mut Emitter,
    ra: &Ra,
    i: &Inst,
    site: &mut crate::panic_rt::SiteCounter,
) -> Result<(), String> {
    let ty = i.ty;
    match &i.op {
        Op::Simd { kind, args, imm } if v128_ra_kind(*kind) => emit_vector(e, ra, i, kind, args, imm)?,
        Op::Load { addr } if ty == FTy::V128 => emit_vector_load(e, ra, i, addr)?,
        Op::Store { addr, val } if ty == FTy::V128 => emit_vector_store(e, ra, addr, val)?,
        Op::Copy { src } if ty == FTy::V128 => emit_vector_copy(e, ra, i, src)?,
        Op::Simd { kind, args, .. } => emit_vector_to_scalar(e, ra, i, kind, args)?,
        Op::Const(c) if ty.is_float() => emit_float_const(e, ra, i, c)?,
        Op::Copy { src } if ty.is_float() => emit_float_copy(e, ra, i, src)?,
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_some() => emit_float_cell_load(e, ra, i, addr)?,
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_some() => emit_float_cell_store(e, ra, i, addr, val)?,
        Op::Load { addr } if ty.is_float() && ra.a.cell(*addr).is_none() => emit_float_load(e, ra, i, addr)?,
        Op::Store { addr, val } if ty.is_float() && ra.a.cell(*addr).is_none() => emit_float_store(e, ra, i, addr, val)?,
        Op::Const(c) => emit_const(e, ra, i, c)?,
        Op::Bin(op, x, y) => emit_binary(e, ra, i, op, x, y)?,
        Op::CheckedBin { op, a, b, msg } => emit_checked_binary(e, ra, i, op, a, b, msg, site)?,
        Op::CheckedDiv { op, a, b, msg_zero, msg_range } => emit_checked_division(e, ra, i, op, a, b, msg_zero, msg_range, site)?,
        Op::CheckedCast { src, from, msg } => emit_checked_conversion(e, ra, i, src, from, msg, site)?,
        Op::CheckedIdx { idx, len, msg } => emit_checked_index(e, ra, i, idx, len, msg, site)?,
        Op::CheckedIdxV { idx, len, msg } => emit_checked_index_dynamic(e, ra, i, idx, len, msg, site)?,
        // ROUND 72 -- explicit "+% -% *%" / "+| -| *|" (SPEC section 13,
        // item L9): never checked, the caller's own well-defined fallback.
        Op::BinWrapSat { kind, op, a, b } => {
            let d = i.dst.ok_or("internal error: wrap/sat binary operation without target")?;
            emit_wrap_sat_ra(e, ra, *kind, *op, ty, *a, *b, d, site)?;
        }
        Op::Cmp { op, ty: oty, a, b } if oty.is_float() => emit_float_compare(e, ra, i, op, oty, a, b)?,
        Op::Cmp { op, ty: oty, a, b } => emit_compare(e, ra, i, op, oty, a, b)?,
        Op::Un(UnOp::Neg, x) if ty.is_float() => emit_float_neg(e, ra, i, x)?,
        Op::Un(UnOp::Sqrt, x) if ty.is_float() => emit_float_sqrt(e, ra, i, x)?,
        Op::Un(UnOp::Bits, x) => emit_bit_pattern(e, ra, i, x)?,
        Op::Un(UnOp::Bswap, x) => emit_bswap(e, ra, i, x)?,
        Op::Un(op, x) => emit_unary(e, ra, i, op, x)?,
        Op::Cast { src, from } if ty.is_float() || from.is_float() => emit_float_conversion(e, ra, i, src, from)?,
        Op::Cast { src, from } => emit_conversion(e, ra, i, src, from)?,
        Op::GcAddr { regs } => {
            let d = i.dst.ok_or("internal error: gc_state without target")?;
            crate::codegen_x86::emit_gc_addr(e, *regs);
            ra.store_dst(e, d, "rax");
        }
        Op::Alloca { .. } => emit_alloca(e, ra, i)?,
        Op::Load { addr } => emit_load(e, ra, i, addr)?,
        Op::Store { addr, val } => emit_store(e, ra, i, addr, val)?,
        Op::PtrAdd { base, off } => emit_ptr_add(e, ra, i, base, off)?,
        Op::Call { name, args } => emit_call(e, ra, i, name, args)?,
        Op::CallIndirect { target, args } => emit_call_indirect(e, ra, i, target, args)?,
        Op::VtabAddr { table } => emit_vtab_addr(e, ra, i, table)?,
        Op::FnRef { name } => emit_fn_ref(e, ra, i, name)?,
        Op::GlobalAddr { name } => emit_global_addr(e, ra, i, name)?,
        Op::Syscall { args } => emit_syscall(e, ra, i, args)?,
        Op::Select { cond, a, b } => emit_select(e, ra, i, cond, a, b)?,
        Op::Copy { src } => emit_copy(e, ra, i, src)?,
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
        Op::AtomicCas { addr, erw, new } => emit_atomic_cas(e, ra, i, addr, erw, new)?,
        Op::ThreadSpawn { arg, stack, ctid } => emit_thread_spawn(e, ra, i, arg, stack, ctid)?,
        Op::ThreadSelf => emit_thread_self(e, ra, i)?,
        Op::AtomicAdd { addr, val } => emit_atomic_add(e, ra, i, addr, val)?,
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
