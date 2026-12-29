// SPDX-License-Identifier: MPL-2.0
//! Functions a kernel calls: each becomes one SPIR-V function. Scalars only, because logical addressing does not let a
//! storage buffer travel as an argument.

use super::body::Body;
use super::module::{inst, Scalar};
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{Expr, FnDecl};
use crate::diag::Span;
use crate::types::Type;

/// A translated helper.
#[derive(Clone, Copy)]
pub(crate) struct Helper {
    id: u32,
    ret: u32,
}

impl<'a> Translator<'a> {
    /// The value of a call to a function of the program; `None` for a function without result.
    pub(crate) fn call_helper(&mut self, name: &str, args: &[Expr], span: Span) -> Result<Option<u32>, Error> {
        let helper = self.helper(name, span)?;
        let mut operands = vec![helper.id];
        for a in args {
            operands.push(self.expr(a)?);
        }
        let has_result = helper.ret != self.module.void();
        let id = self.value(OP_FUNCTION_CALL, helper.ret, &operands);
        Ok(has_result.then_some(id))
    }

    fn helper(&mut self, name: &str, span: Span) -> Result<Helper, Error> {
        if let Some(done) = self.helpers.get(name) {
            return Ok(*done);
        }
        if self.pending.iter().any(|p| p == name) {
            return Err(Error::new(span, format!("'{}' is recursive, a GPU has no call stack", name)));
        }
        let program = self.program;
        let f = program
            .funcs
            .iter()
            .find(|f| f.name == name && f.has_body())
            .ok_or_else(|| Error::new(span, format!("'{}' cannot be called from a kernel", name)))?;
        self.pending.push(name.to_string());
        // The caller's body waits here while the helper is translated.
        let caller = std::mem::take(&mut self.body);
        let done = self.translate_helper(f);
        self.body = caller;
        self.pending.pop();
        let helper = done?;
        self.helpers.insert(name.to_string(), helper);
        Ok(helper)
    }

    fn translate_helper(&mut self, f: &'a FnDecl) -> Result<Helper, Error> {
        let sig = self.signature(f)?;
        let ret = match &sig.ret {
            Type::Void => self.module.void(),
            t => {
                let s = self.scalar_of(t, f.span)?;
                self.module.scalar(s)
            }
        };
        let mut scalars: Vec<Scalar> = Vec::new();
        for (p, t) in f.params.iter().zip(&sig.params) {
            scalars.push(self.scalar_of(t, p.span)?);
        }
        let types: Vec<u32> = scalars.iter().map(|s| self.module.scalar(*s)).collect();
        let ty = self.module.function_type(ret, &types);
        let id = self.module.fresh();
        self.body = Body::default();
        self.body.scopes.push(Default::default());
        let label = self.module.fresh();
        self.body.start_block(label);
        let mut params = Vec::new();
        for ((p, s), t) in f.params.iter().zip(&scalars).zip(&types) {
            let value = self.module.fresh();
            inst(&mut params, OP_FUNCTION_PARAMETER, &[*t, value]);
            self.declare(&p.name, *s, value);
        }
        self.statements(&f.body)?;
        if !self.body.terminated {
            // A function with a result returns on every path (checked by sema).
            let end = if sig.ret == Type::Void { OP_RETURN } else { OP_UNREACHABLE };
            self.body.terminate(end, &[]);
        }
        self.finish_function(ret, id, ty, &params);
        Ok(Helper { id, ret })
    }
}
