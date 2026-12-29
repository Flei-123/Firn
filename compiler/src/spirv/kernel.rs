// SPDX-License-Identifier: MPL-2.0
//! The interface of a `#[compute(N)]` function: the first parameter is the global invocation id, pointer parameters are storage buffers
//! (bindings in order of appearance), scalar parameters are push constant words (in order of appearance).

use super::body::{Body, Name};
use super::module::{inst, Scalar};
use super::opcodes::*;
use super::{Error, Translator};
use crate::ast::{FnDecl, Param};
use crate::types::Type;

/// Every Vulkan device offers at least 128 octets of push constants.
const MAX_PUSH_WORDS: usize = 32;
/// Every Vulkan device offers at least this work group size in x.
const MAX_GROUP: u32 = 128;

pub(crate) const ATTR: &str = "compute";

pub(crate) struct Entry {
    pub id: u32,
    pub inputs: Vec<u32>,
    pub group: u32,
}

fn group_size(f: &FnDecl) -> Result<u32, Error> {
    let attr = f.attrs.iter().find(|a| a.name == ATTR).expect("caller picked the kernel");
    match attr.args.first().and_then(|a| a.parse::<u32>().ok()) {
        Some(n) if (1..=MAX_GROUP).contains(&n) => Ok(n),
        _ => Err(Error::new(attr.span, format!("#[compute(N)] needs a work group size between 1 and {}", MAX_GROUP))),
    }
}

impl<'a> Translator<'a> {
    pub(crate) fn kernel(&mut self, f: &'a FnDecl) -> Result<Entry, Error> {
        let group = group_size(f)?;
        let sig = self.signature(f)?;
        if sig.ret != Type::Void {
            return Err(Error::new(f.span, "a kernel returns nothing, results go into a buffer"));
        }
        let first_is_id = sig.params.first() == Some(&Type::U32);
        if !first_is_id {
            return Err(Error::new(f.span, "the first parameter of a kernel is the invocation id and has the type u32"));
        }
        let id = self.module.fresh();
        self.body = Body::default();
        self.body.scopes.push(Default::default());
        let label = self.module.fresh();
        self.body.start_block(label);
        let gid = self.bind_invocation_id(&f.params[0].name);
        self.bind_resources(&f.params[1..], &sig.params[1..])?;
        self.statements(&f.body)?;
        if !self.body.terminated {
            self.body.terminate(OP_RETURN, &[]);
        }
        let void = self.module.void();
        let ty = self.module.function_type(void, &[]);
        self.finish_function(void, id, ty, &[]);
        Ok(Entry { id, inputs: vec![gid], group })
    }

    fn bind_invocation_id(&mut self, name: &str) -> u32 {
        let u32_ty = self.module.scalar(Scalar::U32);
        let uvec3 = self.module.vector(u32_ty, 3);
        let gid = self.module.variable(STORAGE_INPUT, uvec3);
        self.module.decorate(gid, DECORATION_BUILTIN, &[BUILTIN_GLOBAL_INVOCATION_ID]);
        let all = self.value(OP_LOAD, uvec3, &[gid]);
        let x = self.value(OP_COMPOSITE_EXTRACT, u32_ty, &[all, 0]);
        self.declare(name, Scalar::U32, x);
        gid
    }

    fn bind_resources(&mut self, params: &[Param], types: &[Type]) -> Result<(), Error> {
        let mut binding = 0;
        let mut pushed: Vec<(&Param, Scalar)> = Vec::new();
        for (p, t) in params.iter().zip(types) {
            match t {
                Type::Ptr { mutable, inner, .. } => {
                    let elem = self.buffer_elem(p, inner)?;
                    self.bind_buffer(&p.name, elem, binding, *mutable);
                    binding += 1;
                }
                _ => match self.scalar_of(t, p.span)? {
                    Scalar::Bool => return Err(Error::new(p.span, "a bool cannot be a push constant, pass a u32")),
                    s => pushed.push((p, s)),
                },
            }
        }
        if pushed.len() > MAX_PUSH_WORDS {
            return Err(Error::new(pushed[MAX_PUSH_WORDS].0.span, "too many scalar parameters for push constants"));
        }
        self.bind_push_constants(&pushed);
        Ok(())
    }

    fn buffer_elem(&mut self, p: &Param, inner: &Type) -> Result<Scalar, Error> {
        match self.scalar_of(inner, p.span)? {
            Scalar::Bool => Err(Error::new(p.span, "a buffer holds u32, i32 or f32")),
            s => Ok(s),
        }
    }

    fn bind_buffer(&mut self, name: &str, elem: Scalar, binding: u32, mutable: bool) {
        let t = self.module.scalar(elem);
        let array = self.module.runtime_array(t);
        let block = self.module.block(&[array]);
        let var = self.module.variable(STORAGE_BUFFER, block);
        self.module.decorate(var, DECORATION_DESCRIPTOR_SET, &[0]);
        self.module.decorate(var, DECORATION_BINDING, &[binding]);
        if !mutable {
            self.module.decorate(var, DECORATION_NON_WRITABLE, &[]);
        }
        self.body.bind(name, Name::Buffer { var, elem });
    }

    /// Parameters are immutable, so each word is read once into a local.
    fn bind_push_constants(&mut self, params: &[(&Param, Scalar)]) {
        if params.is_empty() {
            return;
        }
        let members: Vec<u32> = params.iter().map(|(_, s)| self.module.scalar(*s)).collect();
        let block = self.module.block(&members);
        let var = self.module.variable(STORAGE_PUSH_CONSTANT, block);
        for (k, (p, s)) in params.iter().enumerate() {
            let t = self.module.scalar(*s);
            let ptr = self.module.pointer(STORAGE_PUSH_CONSTANT, t);
            let index = self.module.constant(Scalar::U32, k as u32);
            let at = self.value(OP_ACCESS_CHAIN, ptr, &[var, index]);
            let v = self.load(*s, at);
            self.declare(&p.name, *s, v);
        }
    }

    /// Wraps the collected body into `OpFunction .. OpFunctionEnd`.
    pub(crate) fn finish_function(&mut self, ret: u32, id: u32, ty: u32, params: &[u32]) {
        let body = std::mem::take(&mut self.body);
        let out = &mut self.module.functions;
        inst(out, OP_FUNCTION, &[ret, id, 0, ty]);
        out.extend_from_slice(params);
        // The first block: its label, then the variables, then the code.
        out.extend_from_slice(&body.code[..2]);
        out.extend_from_slice(&body.vars);
        out.extend_from_slice(&body.code[2..]);
        inst(out, OP_FUNCTION_END, &[]);
    }
}
