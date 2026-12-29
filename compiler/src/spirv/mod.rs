// SPDX-License-Identifier: MPL-2.0
//! `--emit=spirv`: the `#[compute(N)]` function of a program as a Vulkan compute shader (see README.md).
//! Translates the type checked syntax tree, not FIR: SPIR-V wants the structured control flow the source still has.

mod body;
mod convert;
mod expr;
mod flow;
mod helpers;
mod kernel;
mod module;
mod opcodes;
mod operators;
mod stmt;

use crate::ast::{Expr, FnDecl, Program};
use crate::diag::{Diags, Span};
use crate::fx::HashMap;
use crate::sema::{FnSig, TypeInfo};
use crate::types::Type;
use module::Scalar;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// This compilation emits a kernel: such a program needs no `main`.
pub(crate) fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

pub(crate) fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}

pub(crate) struct Error {
    span: Span,
    message: String,
}

impl Error {
    fn new(span: Span, message: impl Into<String>) -> Error {
        Error { span, message: message.into() }
    }
}

pub(crate) struct Translator<'a> {
    program: &'a Program,
    info: &'a TypeInfo,
    module: module::Module,
    body: body::Body,
    helpers: HashMap<String, helpers::Helper>,
    /// Helpers being translated right now: a call into this list is recursion.
    pending: Vec<String>,
}

impl<'a> Translator<'a> {
    fn scalar_of(&self, t: &Type, span: Span) -> Result<Scalar, Error> {
        match t {
            Type::Bool => Ok(Scalar::Bool),
            Type::U32 => Ok(Scalar::U32),
            Type::I32 => Ok(Scalar::I32),
            Type::F32 => Ok(Scalar::F32),
            other => Err(Error::new(
                span,
                format!("the type {} is not supported in a kernel (bool, u32, i32, f32)", self.info.tcx.name_of(other)),
            )),
        }
    }

    fn type_of(&self, e: &Expr) -> Result<Scalar, Error> {
        self.scalar_of(self.info.expr_ty(e.id), e.span)
    }

    fn signature(&self, f: &FnDecl) -> Result<FnSig, Error> {
        self.info.fns.get(&f.name).cloned().ok_or_else(|| Error::new(f.span, "generic functions cannot run in a kernel"))
    }
}

fn kernel_of(program: &Program) -> Result<&FnDecl, Error> {
    let mut kernels = program.funcs.iter().filter(|f| f.attrs.iter().any(|a| a.name == kernel::ATTR));
    match (kernels.next(), kernels.next()) {
        (Some(one), None) => Ok(one),
        (Some(_), Some(second)) => Err(Error::new(second.span, "one #[compute] function per program")),
        _ => Err(Error::new(Span::new(1, 1, 0), "no #[compute(N)] function in this program")),
    }
}

fn translate(program: &Program, info: &TypeInfo) -> Result<Vec<u32>, Error> {
    let mut t = Translator {
        program,
        info,
        module: module::Module::new(),
        body: body::Body::default(),
        helpers: HashMap::default(),
        pending: Vec::new(),
    };
    let entry = t.kernel(kernel_of(program)?)?;
    Ok(t.module.assemble(entry.id, &entry.inputs, entry.group))
}

/// Writes the module to `target`; the exit code of the compiler.
pub(crate) fn emit(program: &Program, info: &TypeInfo, target: &Path, dg: &mut Diags) -> i32 {
    let words = match translate(program, info) {
        Ok(words) => words,
        Err(e) => {
            dg.error(e.span, e.message);
            dg.print();
            return 1;
        }
    };
    let octets: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    dg.print();
    match std::fs::write(target, octets) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("firnc: cannot write '{}': {}", target.display(), e);
            1
        }
    }
}
