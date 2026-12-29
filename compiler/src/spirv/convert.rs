// SPDX-License-Identifier: MPL-2.0
//! `as` casts and the built-in functions a kernel may call.

use super::module::Scalar;
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{BinOp, Expr};
use crate::diag::Span;

/// The open-ended list of compiler primitives: name, argument type, result type, instruction.
const INTRINSICS: &[(&str, Scalar, Scalar, Intrinsic)] = &[
    ("__sqrt", Scalar::F32, Scalar::F32, Intrinsic::Glsl(GLSL_SQRT)),
    ("__bits", Scalar::F32, Scalar::U32, Intrinsic::Op(OP_BITCAST)),
    ("__f32_from_bits", Scalar::U32, Scalar::F32, Intrinsic::Op(OP_BITCAST)),
];

#[derive(Clone, Copy)]
enum Intrinsic {
    Op(u32),
    Glsl(u32),
}

impl<'a> Translator<'a> {
    pub(crate) fn call(&mut self, name: &str, args: &[Expr], span: Span) -> Result<Option<u32>, Error> {
        // A function of the program wins over a primitive of the same spelling.
        let declared = self.program.funcs.iter().any(|f| f.name == name);
        let primitive = INTRINSICS.iter().find(|i| i.0 == name && !declared);
        let (Some(&(_, from, to, how)), [arg]) = (primitive, args) else {
            return self.call_helper(name, args, span);
        };
        if self.type_of(arg)? != from {
            return Err(Error::new(arg.span, format!("'{}' takes a 32 bit value in a kernel", name)));
        }
        let v = self.expr(arg)?;
        let t = self.module.scalar(to);
        Ok(Some(match how {
            Intrinsic::Op(op) => self.value(op, t, &[v]),
            Intrinsic::Glsl(number) => {
                let set = self.module.glsl();
                self.value(OP_EXT_INST, t, &[set, number, v])
            }
        }))
    }

    pub(crate) fn cast(&mut self, inner: &Expr, whole: &Expr) -> Result<u32, Error> {
        let from = self.type_of(inner)?;
        let to = self.type_of(whole)?;
        let v = self.expr(inner)?;
        if from == to {
            return Ok(v);
        }
        let t = self.module.scalar(to);
        use Scalar::{Bool, F32, I32, U32};
        Ok(match (from, to) {
            (U32, I32) | (I32, U32) => self.value(OP_BITCAST, t, &[v]),
            (U32, F32) => self.value(OP_CONVERT_U_TO_F, t, &[v]),
            (I32, F32) => self.value(OP_CONVERT_S_TO_F, t, &[v]),
            (F32, U32 | I32) => self.float_to_int(v, to, whole.span)?,
            (Bool, U32 | I32) => {
                let one = self.module.constant(to, 1);
                let zero = self.module.constant(to, 0);
                self.value(OP_SELECT, t, &[v, one, zero])
            }
            _ => return Err(Error::new(whole.span, "this cast is not supported in a kernel")),
        })
    }

    /// The CPU converts through 64 bits and keeps the low 32 (`-1.5 as u32` is 4294967295), and NaN gives 0. SPIR-V
    /// leaves out-of-range conversions open, so the two ranges are converted apart and selected. Beyond
    /// [-2^31, 2^32) the GPU gives 0.
    fn float_to_int(&mut self, v: u32, to: Scalar, span: Span) -> Result<u32, Error> {
        let signed_low = self.float_constant(-2_147_483_648.0);
        let signed_end = self.float_constant(2_147_483_648.0);
        let unsigned_end = self.float_constant(4_294_967_296.0);
        let is_signed = self.within(v, signed_low, signed_end, span)?;
        let is_high = self.within(v, signed_end, unsigned_end, span)?;
        let u32_ty = self.module.scalar(Scalar::U32);
        let i32_ty = self.module.scalar(Scalar::I32);
        let signed = self.value(OP_CONVERT_F_TO_S, i32_ty, &[v]);
        let signed = self.value(OP_BITCAST, u32_ty, &[signed]);
        let high = self.value(OP_CONVERT_F_TO_U, u32_ty, &[v]);
        let zero = self.module.constant(Scalar::U32, 0);
        let rest = self.value(OP_SELECT, u32_ty, &[is_high, high, zero]);
        let word = self.value(OP_SELECT, u32_ty, &[is_signed, signed, rest]);
        if to == Scalar::U32 {
            return Ok(word);
        }
        Ok(self.value(OP_BITCAST, i32_ty, &[word]))
    }

    fn float_constant(&mut self, x: f32) -> u32 {
        self.module.constant(Scalar::F32, x.to_bits())
    }

    /// `low <= v < end`, false for NaN.
    fn within(&mut self, v: u32, low: u32, end: u32, span: Span) -> Result<u32, Error> {
        let above = self.compare(BinOp::Ge, Scalar::F32, v, low, span)?;
        let below = self.compare(BinOp::Lt, Scalar::F32, v, end, span)?;
        self.arithmetic(BinOp::And, Scalar::Bool, above, below, span)
    }
}
