// SPDX-License-Identifier: MPL-2.0
//! x86-64 code of the scalar u64 intrinsics, shared by the stack path (`simd.rs`) and the register
//! allocator. Operands arrive in `rax` and `rcx`, the result leaves in `rax`. Only baseline
//! instructions: `tzcnt`, `lzcnt` and `mulx` need a CPU check.

use crate::codegen_x86::Emitter;
use crate::simd::SimdKind;

pub(crate) fn emit(e: &mut Emitter, kind: &SimdKind) {
    match kind {
        SimdKind::Ctz64 => {
            // `bsf` leaves the target undefined for a zero source.
            e.line("bsf rax, rax");
            e.line("mov ecx, 64");
            e.line("cmovz rax, rcx");
        }
        SimdKind::Clz64 => {
            // `bsr` gives the index of the top bit, `index ^ 63` the zeros above it.
            // 127 stands in for zero because 127 ^ 63 = 64.
            e.line("bsr rax, rax");
            e.line("mov ecx, 127");
            e.line("cmovz rax, rcx");
            e.line("xor rax, 63");
        }
        SimdKind::MulHi64 => {
            // Writes rdx as well: `regalloc/regs.rs::inst_clobbers` has to know.
            e.line("mul rcx");
            e.line("mov rax, rdx");
        }
        _ => unreachable!("not a scalar u64 intrinsic: {:?}", kind),
    }
}
