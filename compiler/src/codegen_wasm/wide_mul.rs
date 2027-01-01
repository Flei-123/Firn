// SPDX-License-Identifier: MPL-2.0
//! The upper half of a u64 product, which WebAssembly has no instruction for.

use super::*;

impl Fx<'_> {
    /// Four 32 bit products. With `t = (al*bl >> 32) + ah*bl` and `u = al*bh + (t & 0xffffffff)`
    /// the result is `ah*bh + (t >> 32) + (u >> 32)`; neither sum can overflow 64 bits.
    pub(super) fn scalar_mulhi64(&mut self, i: &Inst, a: Val, b: Val) {
        let t = self.tmp(VT::I64);
        self.half(a, false);
        self.half(b, false);
        self.num(w::I64_MUL);
        self.shift_down();
        self.half(a, true);
        self.half(b, false);
        self.num(w::I64_MUL);
        self.num(w::I64_ADD);
        self.ins(Ins::LocalSet(t));

        self.half(a, true);
        self.half(b, true);
        self.num(w::I64_MUL);
        self.ins(Ins::LocalGet(t));
        self.shift_down();
        self.num(w::I64_ADD);
        self.half(a, false);
        self.half(b, true);
        self.num(w::I64_MUL);
        self.ins(Ins::LocalGet(t));
        self.low_bits();
        self.num(w::I64_ADD);
        self.shift_down();
        self.num(w::I64_ADD);

        self.release(VT::I64, t);
        self.put(i, VT::I64);
    }

    fn half(&mut self, v: Val, upper: bool) {
        self.get(v, VT::I64);
        if upper {
            self.shift_down();
        } else {
            self.low_bits();
        }
    }

    fn shift_down(&mut self) {
        self.ins(Ins::I64Const(32));
        self.num(w::I64_SHR_U);
    }

    fn low_bits(&mut self) {
        self.ins(Ins::I64Const(0xffff_ffff));
        self.num(w::I64_AND);
    }
}
