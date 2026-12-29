// SPDX-License-Identifier: MPL-2.0
//! Which SPIR-V instruction an operator is, by the type it works on. Integer overflow wraps on the GPU: a kernel has no panic.

use super::module::Scalar;
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::BinOp;
use crate::diag::Span;

fn arithmetic_code(op: BinOp, ty: Scalar) -> Option<u32> {
    use BinOp::*;
    use Scalar::{Bool, F32, I32, U32};
    Some(match (op, ty) {
        (Add, F32) => OP_F_ADD,
        (Sub, F32) => OP_F_SUB,
        (Mul, F32) => OP_F_MUL,
        (Div, F32) => OP_F_DIV,
        (Rem, F32) => OP_F_REM,
        (Add | AddWrap, U32 | I32) => OP_I_ADD,
        (Sub | SubWrap, U32 | I32) => OP_I_SUB,
        (Mul | MulWrap, U32 | I32) => OP_I_MUL,
        (Div, U32) => OP_U_DIV,
        (Div, I32) => OP_S_DIV,
        (Rem, U32) => OP_U_MOD,
        // The remainder takes the sign of the dividend, as on the CPU.
        (Rem, I32) => OP_S_REM,
        (And, U32 | I32) => OP_BITWISE_AND,
        (Or, U32 | I32) => OP_BITWISE_OR,
        (Xor, U32 | I32) => OP_BITWISE_XOR,
        (And, Bool) => OP_LOGICAL_AND,
        (Shl, U32 | I32) => OP_SHIFT_LEFT_LOGICAL,
        (Shr, U32) => OP_SHIFT_RIGHT_LOGICAL,
        (Shr, I32) => OP_SHIFT_RIGHT_ARITHMETIC,
        _ => return None,
    })
}

fn compare_code(op: BinOp, ty: Scalar) -> Option<u32> {
    use BinOp::*;
    use Scalar::{Bool, F32, I32, U32};
    Some(match (op, ty) {
        (Eq, U32 | I32) => OP_I_EQUAL,
        (Ne, U32 | I32) => OP_I_NOT_EQUAL,
        (Lt, U32) => OP_U_LESS_THAN,
        (Le, U32) => OP_U_LESS_THAN_EQUAL,
        (Gt, U32) => OP_U_GREATER_THAN,
        (Ge, U32) => OP_U_GREATER_THAN_EQUAL,
        (Lt, I32) => OP_S_LESS_THAN,
        (Le, I32) => OP_S_LESS_THAN_EQUAL,
        (Gt, I32) => OP_S_GREATER_THAN,
        (Ge, I32) => OP_S_GREATER_THAN_EQUAL,
        (Eq, F32) => OP_F_ORD_EQUAL,
        // NaN != NaN is true.
        (Ne, F32) => OP_F_UNORD_NOT_EQUAL,
        (Lt, F32) => OP_F_ORD_LESS_THAN,
        (Le, F32) => OP_F_ORD_LESS_THAN_EQUAL,
        (Gt, F32) => OP_F_ORD_GREATER_THAN,
        (Ge, F32) => OP_F_ORD_GREATER_THAN_EQUAL,
        (Eq, Bool) => OP_LOGICAL_EQUAL,
        (Ne, Bool) => OP_LOGICAL_NOT_EQUAL,
        _ => return None,
    })
}

fn unsupported(span: Span) -> Error {
    Error::new(span, "this operator is not supported in a kernel")
}

impl<'a> Translator<'a> {
    pub(crate) fn arithmetic(&mut self, op: BinOp, ty: Scalar, l: u32, r: u32, span: Span) -> Result<u32, Error> {
        let code = arithmetic_code(op, ty).ok_or_else(|| unsupported(span))?;
        let t = self.module.scalar(ty);
        let id = self.value(code, t, &[l, r]);
        if ty == Scalar::F32 {
            // Without this a driver may fuse a*b+c and the result differs from the CPU.
            self.module.decorate(id, DECORATION_NO_CONTRACTION, &[]);
        }
        Ok(id)
    }

    pub(crate) fn compare(&mut self, op: BinOp, ty: Scalar, l: u32, r: u32, span: Span) -> Result<u32, Error> {
        let code = compare_code(op, ty).ok_or_else(|| unsupported(span))?;
        let t = self.module.scalar(Scalar::Bool);
        Ok(self.value(code, t, &[l, r]))
    }
}
