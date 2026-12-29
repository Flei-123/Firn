// SPDX-License-Identifier: MPL-2.0
//! Expressions: literals, names, buffer elements, unary and binary operators.

use super::body::Name;
use super::module::Scalar;
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{BinOp, Expr, ExprKind, UnOp};
use crate::types::Type;

impl<'a> Translator<'a> {
    pub(crate) fn expr(&mut self, e: &Expr) -> Result<u32, Error> {
        match &e.kind {
            ExprKind::Int(v) => {
                let ty = self.type_of(e)?;
                // A float-typed integer literal means the number, not its bits.
                let bits = if ty == Scalar::F32 { (*v as f32).to_bits() } else { *v as u32 };
                Ok(self.module.constant(ty, bits))
            }
            ExprKind::Bool(b) => Ok(self.module.constant(Scalar::Bool, u32::from(*b))),
            ExprKind::Float(_, bits) | ExprKind::FloatF32(bits) => {
                self.type_of(e)?;
                Ok(self.module.constant(Scalar::F32, *bits))
            }
            ExprKind::Ident(name) => self.named(name, e),
            ExprKind::Unary(UnOp::Deref, pointer) => {
                let (at, ty) = self.element(pointer)?;
                Ok(self.load(ty, at))
            }
            ExprKind::Unary(op, inner) => self.unary(*op, inner, e),
            ExprKind::Binary(BinOp::LAnd, l, r) => self.short_circuit(true, l, r),
            ExprKind::Binary(BinOp::LOr, l, r) => self.short_circuit(false, l, r),
            ExprKind::Binary(op, l, r) => self.binary(*op, l, r),
            ExprKind::Cast(inner, _) => self.cast(inner, e),
            ExprKind::Call(name, args, span) => self
                .call(name, args, *span)?
                .ok_or_else(|| Error::new(e.span, "this call has no result")),
            _ => Err(Error::new(e.span, "this expression is not supported in a kernel")),
        }
    }

    fn named(&mut self, name: &str, e: &Expr) -> Result<u32, Error> {
        match self.body.lookup(name) {
            Some(Name::Local { var, ty }) => Ok(self.load(ty, var)),
            Some(Name::Buffer { .. }) => Err(Error::new(e.span, "a buffer is only used as `*(buffer + index)`")),
            None => {
                let Some((ty, value)) = self.info.consts.get(name).cloned() else {
                    return Err(Error::new(e.span, format!("'{}' is not usable in a kernel", name)));
                };
                let s = self.scalar_of(&ty, e.span)?;
                // A float constant is stored as its bit pattern.
                Ok(self.module.constant(s, value as u32))
            }
        }
    }

    fn unary(&mut self, op: UnOp, inner: &Expr, whole: &Expr) -> Result<u32, Error> {
        let ty = self.type_of(whole)?;
        let v = self.expr(inner)?;
        let code = match (op, ty) {
            (UnOp::Neg, Scalar::I32) => OP_S_NEGATE,
            (UnOp::Neg, Scalar::F32) => OP_F_NEGATE,
            (UnOp::Not, Scalar::Bool) => OP_LOGICAL_NOT,
            (UnOp::BitNot, Scalar::U32 | Scalar::I32) => OP_NOT,
            _ => return Err(Error::new(whole.span, "this operator is not supported in a kernel")),
        };
        let t = self.module.scalar(ty);
        Ok(self.value(code, t, &[v]))
    }

    fn binary(&mut self, op: BinOp, left: &Expr, right: &Expr) -> Result<u32, Error> {
        let ty = self.type_of(left)?;
        let l = self.expr(left)?;
        let r = self.expr(right)?;
        if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
            self.compare(op, ty, l, r, left.span)
        } else {
            self.arithmetic(op, ty, l, r, left.span)
        }
    }

    /// The buffer element behind the pointer expression of `*pointer`.
    pub(crate) fn element(&mut self, pointer: &Expr) -> Result<(u32, Scalar), Error> {
        let (var, elem, index) = self.pointer(pointer)?;
        let index = match index {
            Some(i) => i,
            None => self.module.constant(Scalar::U32, 0),
        };
        let t = self.module.scalar(elem);
        let ptr = self.module.pointer(STORAGE_BUFFER, t);
        let first_member = self.module.constant(Scalar::U32, 0);
        Ok((self.value(OP_ACCESS_CHAIN, ptr, &[var, first_member, index]), elem))
    }

    /// `buffer`, `buffer + i`, `buffer + i + j`: the buffer and the element index.
    fn pointer(&mut self, e: &Expr) -> Result<(u32, Scalar, Option<u32>), Error> {
        match &e.kind {
            ExprKind::Ident(name) => match self.body.lookup(name) {
                Some(Name::Buffer { var, elem }) => Ok((var, elem, None)),
                _ => Err(Error::new(e.span, format!("'{}' is not a buffer parameter of the kernel", name))),
            },
            ExprKind::Binary(BinOp::Add, base, offset) => {
                let (var, elem, so_far) = self.pointer(base)?;
                let more = self.index(offset)?;
                let sum = match so_far {
                    Some(a) => {
                        let t = self.module.scalar(Scalar::U32);
                        self.value(OP_I_ADD, t, &[a, more])
                    }
                    None => more,
                };
                Ok((var, elem, Some(sum)))
            }
            _ => Err(Error::new(e.span, "a buffer is addressed as `buffer + index`")),
        }
    }

    /// An element index: u32 or i32. `i as usize`, the usual spelling, is the same number here, and so is a literal,
    /// which the type checker types as usize next to a pointer.
    fn index(&mut self, e: &Expr) -> Result<u32, Error> {
        if let ExprKind::Int(v) = e.kind {
            let v = u32::try_from(v).map_err(|_| Error::new(e.span, "a buffer index is a u32 or an i32"))?;
            return Ok(self.module.constant(Scalar::U32, v));
        }
        let plain = match &e.kind {
            ExprKind::Cast(inner, _) if *self.info.expr_ty(e.id) == Type::Usize => inner,
            _ => e,
        };
        match self.type_of(plain)? {
            Scalar::U32 => self.expr(plain),
            Scalar::I32 => {
                let v = self.expr(plain)?;
                let t = self.module.scalar(Scalar::U32);
                Ok(self.value(OP_BITCAST, t, &[v]))
            }
            _ => Err(Error::new(e.span, "a buffer index is a u32 or an i32")),
        }
    }
}
