// SPDX-License-Identifier: MPL-2.0
//! Operation classes the allocator cares about (two-address, commutative, SSE, v128).

use super::*;

/// ROUND TEMPO 4 -- the vector instructions that THIS path can emit itself.
/// Everything else `unsupported_basic` sends on to the basic path.
pub(crate) fn v128_ra_kind(k: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        k,
        K::Load
            | K::Store
            | K::Store64
            | K::LoadWide
            | K::StoreWide
            | K::LowU64
            | K::Half
            | K::Join
            | K::Zero
            | K::FromU64
            | K::UnpackLo32
            | K::UnpackHi32
            | K::UnpackLo8
            | K::UnpackHi8
            | K::MulLo16
            | K::Add16
            | K::Sub16
            | K::Packus16
            | K::MinF32
            | K::MaxF32
            | K::DivF32
            | K::AddF64
            | K::SubF64
            | K::MulF64
            | K::DivF64
            | K::MinU8
            | K::MaxU8
            | K::MulLo32
            | K::AddSatU8
            | K::SubSatU8
            | K::AddF32
            | K::SubF32
            | K::MulF32
            | K::Shuffle32
            | K::UnpackLo64
            | K::UnpackHi64
            | K::UnpackLo16
            | K::UnpackHi16
            | K::Add64
            | K::Add8
            | K::Packs32
            | K::Packus32
            | K::Packs16
            | K::MinI16
            | K::MaxI16
            | K::MinI32
            | K::MaxI32
            | K::CmpEq8
            | K::CmpEq16
            | K::MulHi16
            | K::SadU8
            | K::MaddUbs
            | K::MaddWd
            | K::ShufF32
            | K::SqrtF32
            | K::RcpF32
            | K::RsqrtF32
            | K::Shl32
            | K::Shr32
            | K::Shl64
            | K::Shr64
            | K::ShlBytes
            | K::ShrBytes
            | K::Srl16
            // ROUND TEMPO 5: convert, compare, combine -- all
            // simple two-operand forms without special rules.
            | K::TruncF32I32
            | K::CvtI32F32
            | K::CmpLtF32
            | K::CmpLeF32
            | K::CmpNltF32
            | K::CmpGt32
            | K::And
            | K::AndNot
            | K::Or
            | K::Xor
            | K::Add32
            | K::Sub32
            | K::Sub64
            | K::ShuffleB
            | K::AlignR
            | K::Blend16
            | K::Pclmul
    )
}

/// **ROUND TEMPO 10** — does this vector instruction calculate IN its first
/// operand?
///
/// SSE has no three-operand form: `mulps d, s` means `d = d * s`. The
/// generator therefore first copies the first operand into the destination (`movaps d, a`)
/// and then calculates. If `a` is dead after this instruction anyway, the
/// copy is superfluous — `a` and `d` may have the same register. Exactly
/// these instructions are meant.
pub(crate) fn two_address_simd(k: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        k,
        K::AddF32
            | K::SubF32
            | K::MulF32
            | K::CmpLtF32
            | K::CmpLeF32
            | K::CmpNltF32
            | K::CmpGt32
            | K::And
            | K::AndNot
            | K::Or
            | K::Xor
            | K::Add32
            | K::Sub32
            | K::Sub64
            | K::UnpackLo32
            | K::UnpackHi32
            | K::UnpackLo8
            | K::UnpackHi8
            | K::MulLo16
            | K::Add16
            | K::Sub16
            | K::Packus16
            | K::MinF32
            | K::MaxF32
            | K::DivF32
            | K::AddF64
            | K::SubF64
            | K::MulF64
            | K::DivF64
            | K::MinU8
            | K::MaxU8
            | K::MulLo32
            | K::AddSatU8
            | K::SubSatU8
            | K::UnpackLo64
            | K::UnpackHi64
            | K::UnpackLo16
            | K::UnpackHi16
            | K::Add64
            | K::Add8
            | K::Packs32
            | K::Packus32
            | K::Packs16
            | K::MinI16
            | K::MaxI16
            | K::MinI32
            | K::MaxI32
            | K::CmpEq8
            | K::CmpEq16
            | K::MulHi16
            | K::SadU8
            | K::MaddUbs
            | K::MaddWd
            | K::ShufF32
            | K::Shl32
            | K::Shr32
            | K::Shl64
            | K::Shr64
            | K::ShlBytes
            | K::ShrBytes
            | K::Srl16
    )
}

/// The same for the four basic arithmetic operations on floating-point numbers (`addss`,
/// `subss`, `mulss`, `divss` and their `sd` versions).
pub(super) fn two_address_bin(op: BinOp) -> bool {
    matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div)
}

/// Commutative integer operators: `emit_bin` may swap the operands when the
/// second one already lives in the target register.
pub(super) fn int_commutative_bin(op: BinOp) -> bool {
    matches!(op, BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor)
}

/// The instructions that read their vector from its `xmm` register and give an integer.
pub(super) fn vector_to_scalar(k: crate::simd::SimdKind) -> bool {
    use crate::simd::SimdKind as K;
    matches!(
        k,
        K::GetU32 | K::GetU16 | K::GetU64 | K::MoveMaskF32 | K::MoveMaskF64 | K::MoveMask8
    )
}

/// Does this type belong in the SSE class (floating-point number or vector)?
pub(super) fn sse_class(t: FTy) -> bool {
    t.is_float() || t.is_vector()
}
