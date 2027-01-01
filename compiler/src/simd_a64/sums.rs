// SPDX-License-Identifier: MPL-2.0
//! NEON forms of `psadbw`, `pmaddwd` and `pmaddubsw`, which A64 has no single instruction for.

use super::*;

/// |a - b| per byte, then three pairwise widening adds leave one sum per 64 bit lane.
pub(super) fn sad_u8(e: &mut Emitter, fr: &Frame, d: Val, a: Val, b: Val) {
    let va = vsrc(e, fr, VA, a);
    let vb = vsrc(e, fr, VB, b);
    e.line(&format!("uabd {}.16b, {}.16b, {}.16b", VR, va, vb));
    e.line(&format!("uaddlp {}.8h, {}.16b", VR, VR));
    e.line(&format!("uaddlp {}.4s, {}.8h", VR, VR));
    e.line(&format!("uaddlp {}.2d, {}.4s", VR, VR));
    vstore(e, fr, d, VR);
}

/// `addp` wraps like `pmaddwd` does on the one overflowing input (all four lanes -32768).
pub(super) fn madd_wd(e: &mut Emitter, fr: &Frame, d: Val, a: Val, b: Val) {
    let va = vsrc(e, fr, VA, a);
    let vb = vsrc(e, fr, VB, b);
    e.line(&format!("smull {}.4s, {}.4h, {}.4h", VR, va, vb));
    e.line(&format!("smull2 {}.4s, {}.8h, {}.8h", VT, va, vb));
    e.line(&format!("addp {}.4s, {}.4s, {}.4s", VR, VR, VT));
    vstore(e, fr, d, VR);
}

/// `a` is unsigned, `b` signed; every product fits in 16 bits, only the pair sum saturates.
pub(super) fn madd_ubs(e: &mut Emitter, fr: &Frame, d: Val, a: Val, b: Val) {
    let va = vsrc(e, fr, VA, a);
    let vb = vsrc(e, fr, VB, b);
    e.line(&format!("uxtl {}.8h, {}.8b", VR, va));
    e.line(&format!("sxtl {}.8h, {}.8b", VT, vb));
    e.line(&format!("mul {}.8h, {}.8h, {}.8h", VR, VR, VT));
    e.line(&format!("uxtl2 {}.8h, {}.16b", VT, va));
    e.line(&format!("sxtl2 {}.8h, {}.16b", VZ, vb));
    e.line(&format!("mul {}.8h, {}.8h, {}.8h", VT, VT, VZ));
    e.line(&format!("uzp1 {}.8h, {}.8h, {}.8h", VZ, VR, VT));
    e.line(&format!("uzp2 {}.8h, {}.8h, {}.8h", VT, VR, VT));
    e.line(&format!("sqadd {}.8h, {}.8h, {}.8h", VR, VZ, VT));
    vstore(e, fr, d, VR);
}
