// SPDX-License-Identifier: MPL-2.0
//! AVX2 for programs built for any x86-64: the vectorizer puts a loop on 256-bit vectors in front
//! of its SSE2 loop and enters it only when the processor of this run has AVX2.

mod emit;
mod probe;

pub(crate) use emit::{emit, is_wide, lane_instruction, Places};
pub(crate) use probe::{runtime_asm, AVX2_CELL, PROBE};

use crate::fir::{FTy, Func};

/// Whether this build may contain wide loops.
///
/// A kernel saves no `ymm` registers for its interrupted code, and an object or shared library has
/// no `_start` that would look at the processor.
pub(crate) fn enabled() -> bool {
    crate::target::x86_64_machine()
        && !crate::target::freestanding()
        && !crate::prof::is_kernel()
        && !crate::target::shared()
        && std::env::var_os("FIRN_NO_AVX2").is_none()
}

pub(crate) fn used_by(f: &Func) -> bool {
    f.val_types.contains(&FTy::V256)
}
