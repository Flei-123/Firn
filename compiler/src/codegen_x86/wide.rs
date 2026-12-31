// SPDX-License-Identifier: MPL-2.0
//! `V256` instructions on the base path (`wide/`): every value lives in the frame.

use super::{load_full, store_dst, Emitter, Frame};
use crate::fir::{Inst, Val};
use crate::wide::Places;

struct Slots<'a>(&'a Frame);

impl Slots<'_> {
    fn slot(&self, v: Val) -> String {
        format!("ymmword ptr [rbp-{}]", self.0.slot[v as usize])
    }
}

impl Places for Slots<'_> {
    fn vector(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        e.line(&format!("vmovdqu {}, {}", scratch, self.slot(v)));
        scratch.to_string()
    }

    fn operand(&self, v: Val) -> String {
        self.slot(v)
    }

    fn target(&self, _d: Val) -> String {
        "ymm0".to_string()
    }

    fn finish(&self, e: &mut Emitter, d: Val, from: &str) {
        e.line(&format!("vmovdqu {}, {}", self.slot(d), from));
    }

    fn half(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        crate::simd::reg_from_slot(e, self.0, scratch, v);
        scratch.to_string()
    }

    fn finish_half(&self, e: &mut Emitter, d: Val, from: &str) {
        crate::simd::slot_from_reg(e, self.0, d, from);
    }

    fn load_scalar(&self, e: &mut Emitter, to: &str, v: Val) {
        load_full(e, self.0, to, v);
    }

    fn store_scalar(&self, e: &mut Emitter, d: Val, from: &str) {
        store_dst(e, self.0, d, from);
    }

    fn address(&self, e: &mut Emitter, v: Val) -> String {
        load_full(e, self.0, "rax", v);
        "[rax]".to_string()
    }
}

pub(super) fn emit_wide(e: &mut Emitter, fr: &Frame, i: &Inst) -> Result<(), String> {
    // The cache of the base path hands out `xmm0` too and knows no `ymm` value.
    crate::simd::xflush(e, fr);
    crate::wide::emit(e, &Slots(fr), i)
}
