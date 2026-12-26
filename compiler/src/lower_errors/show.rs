// SPDX-License-Identifier: MPL-2.0
//! The arguments of `io.fmt_shape` behind `f"{e}"`: address of the value and
//! its description as a constant text (`errors/show.rs`).

use crate::ast::Expr;
use crate::fir::{FTy, Op, Val};
use crate::lower::Lower;

impl Lower<'_> {
    pub(crate) fn push_shown_value(&mut self, value: &Expr, vals: &mut Vec<Val>) -> Option<()> {
        let t = self.ty_of(value);
        let addr = self.lower_addr(value)?;
        let text = crate::errors::show::describe(&self.info.tcx, &t);
        let name = crate::statics::intern_text(text.as_bytes());
        let desc = self.push(FTy::Ptr, Op::GlobalAddr { name });
        let len = self.constant(FTy::U64, text.len() as i128);
        vals.extend([addr, desc, len]);
        Some(())
    }
}
