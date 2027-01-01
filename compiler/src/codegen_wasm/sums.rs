// SPDX-License-Identifier: MPL-2.0
//! WebAssembly forms of `psadbw` and `pmaddubsw`, which it has no single instruction for.

use super::*;

impl Fx<'_> {
    /// |a - b| = max - min per byte, then widen in pairs up to one sum per 64 bit lane.
    pub(super) fn simd_sad_u8(&mut self, i: &Inst, a: Val, b: Val) {
        let v = VT::V128;
        self.get(a, v);
        self.get(b, v);
        self.ins(Ins::SimdOp(w::I8X16_MAX_U));
        self.get(a, v);
        self.get(b, v);
        self.ins(Ins::SimdOp(w::I8X16_MIN_U));
        self.ins(Ins::SimdOp(w::I8X16_SUB_SAT_U));
        self.ins(Ins::SimdOp(w::I16X8_EXTADD_PAIRWISE_I8X16_U));
        self.ins(Ins::SimdOp(w::I32X4_EXTADD_PAIRWISE_I16X8_U));
        let t = self.tmp(v);
        self.ins(Ins::LocalTee(t));
        self.ins(Ins::I32Const(32));
        self.ins(Ins::SimdOp(w::I64X2_SHR_U));
        self.ins(Ins::LocalGet(t));
        let mut low = [0u8; 16];
        low[0..4].fill(0xff);
        low[8..12].fill(0xff);
        self.ins(Ins::V128Const(low));
        self.ins(Ins::SimdOp(w::V128_AND));
        self.ins(Ins::SimdOp(w::I64X2_ADD));
        self.release(v, t);
        self.put(i, v);
    }

    /// Even and odd bytes are widened inside their 16 bit lane (`a` zero-, `b` sign-extended),
    /// multiplied, and the two products added with signed saturation.
    pub(super) fn simd_madd_ubs(&mut self, i: &Inst, a: Val, b: Val) {
        let v = VT::V128;
        self.get(a, v);
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHL));
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHR_U));
        self.get(b, v);
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHL));
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHR_S));
        self.ins(Ins::SimdOp(w::I16X8_MUL));
        self.get(a, v);
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHR_U));
        self.get(b, v);
        self.ins(Ins::I32Const(8));
        self.ins(Ins::SimdOp(w::I16X8_SHR_S));
        self.ins(Ins::SimdOp(w::I16X8_MUL));
        self.ins(Ins::SimdOp(w::I16X8_ADD_SAT_S));
        self.put(i, v);
    }
}
