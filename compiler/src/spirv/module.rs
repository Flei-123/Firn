// SPDX-License-Identifier: MPL-2.0
//! The module under construction: ids, the sections in the order the specification demands, and one declaration per type and constant.

use super::opcodes::*;
use crate::fx::HashMap;

/// Appends one instruction; the first word carries the length.
pub fn inst(out: &mut Vec<u32>, op: u32, operands: &[u32]) {
    out.push(((operands.len() as u32 + 1) << 16) | op);
    out.extend_from_slice(operands);
}

/// A literal string: UTF-8, zero terminated, padded to words.
pub fn string_words(text: &str) -> Vec<u32> {
    let mut octets = text.as_bytes().to_vec();
    octets.resize(octets.len() + 4 - octets.len() % 4, 0);
    octets.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

/// The scalar types a kernel can compute with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scalar {
    Bool,
    U32,
    I32,
    F32,
}

#[derive(Default)]
pub struct Module {
    next: u32,
    pub imports: Vec<u32>,
    pub decorations: Vec<u32>,
    /// Types, constants and global variables, in order of declaration.
    pub globals: Vec<u32>,
    pub functions: Vec<u32>,
    types: HashMap<(u32, Vec<u32>), u32>,
    constants: HashMap<(u32, u32), u32>,
    glsl: Option<u32>,
}

impl Module {
    pub fn new() -> Module {
        Module { next: 1, ..Module::default() }
    }

    pub fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    /// SPIR-V forbids declaring the same non-aggregate type twice.
    fn ty(&mut self, op: u32, operands: &[u32]) -> u32 {
        let key = (op, operands.to_vec());
        if let Some(&id) = self.types.get(&key) {
            return id;
        }
        let id = self.fresh();
        let mut words = vec![id];
        words.extend_from_slice(operands);
        inst(&mut self.globals, op, &words);
        self.types.insert(key, id);
        id
    }

    pub fn void(&mut self) -> u32 {
        self.ty(OP_TYPE_VOID, &[])
    }

    pub fn scalar(&mut self, s: Scalar) -> u32 {
        match s {
            Scalar::Bool => self.ty(OP_TYPE_BOOL, &[]),
            Scalar::U32 => self.ty(OP_TYPE_INT, &[32, 0]),
            Scalar::I32 => self.ty(OP_TYPE_INT, &[32, 1]),
            Scalar::F32 => self.ty(OP_TYPE_FLOAT, &[32]),
        }
    }

    pub fn vector(&mut self, elem: u32, len: u32) -> u32 {
        self.ty(OP_TYPE_VECTOR, &[elem, len])
    }

    pub fn pointer(&mut self, class: u32, target: u32) -> u32 {
        self.ty(OP_TYPE_POINTER, &[class, target])
    }

    pub fn function_type(&mut self, ret: u32, params: &[u32]) -> u32 {
        let mut operands = vec![ret];
        operands.extend_from_slice(params);
        self.ty(OP_TYPE_FUNCTION, &operands)
    }

    pub fn runtime_array(&mut self, elem: u32) -> u32 {
        let known = self.types.len();
        let id = self.ty(OP_TYPE_RUNTIME_ARRAY, &[elem]);
        if self.types.len() > known {
            // All element types are 32 bit wide.
            self.decorate(id, DECORATION_ARRAY_STRIDE, &[4]);
        }
        id
    }

    /// A `Block` struct with the members at the given offsets. Never shared:
    /// the decorations belong to this one declaration.
    pub fn block(&mut self, members: &[u32]) -> u32 {
        let id = self.fresh();
        let mut operands = vec![id];
        operands.extend_from_slice(members);
        inst(&mut self.globals, OP_TYPE_STRUCT, &operands);
        self.decorate(id, DECORATION_BLOCK, &[]);
        for k in 0..members.len() as u32 {
            inst(&mut self.decorations, OP_MEMBER_DECORATE, &[id, k, DECORATION_OFFSET, k * 4]);
        }
        id
    }

    pub fn decorate(&mut self, id: u32, decoration: u32, literals: &[u32]) {
        let mut operands = vec![id, decoration];
        operands.extend_from_slice(literals);
        inst(&mut self.decorations, OP_DECORATE, &operands);
    }

    pub fn variable(&mut self, class: u32, target: u32) -> u32 {
        let ptr = self.pointer(class, target);
        let id = self.fresh();
        inst(&mut self.globals, OP_VARIABLE, &[ptr, id, class]);
        id
    }

    pub fn constant(&mut self, s: Scalar, bits: u32) -> u32 {
        let ty = self.scalar(s);
        if let Some(&id) = self.constants.get(&(ty, bits)) {
            return id;
        }
        let id = self.fresh();
        match s {
            Scalar::Bool => {
                let op = if bits != 0 { OP_CONSTANT_TRUE } else { OP_CONSTANT_FALSE };
                inst(&mut self.globals, op, &[ty, id]);
            }
            _ => inst(&mut self.globals, OP_CONSTANT, &[ty, id, bits]),
        }
        self.constants.insert((ty, bits), id);
        id
    }

    /// The id of the `GLSL.std.450` instruction set.
    pub fn glsl(&mut self) -> u32 {
        if let Some(id) = self.glsl {
            return id;
        }
        let id = self.fresh();
        let mut operands = vec![id];
        operands.extend(string_words("GLSL.std.450"));
        inst(&mut self.imports, OP_EXT_INST_IMPORT, &operands);
        self.glsl = Some(id);
        id
    }

    /// The finished module with one compute entry point called `main`.
    pub fn assemble(self, entry: u32, inputs: &[u32], group: u32) -> Vec<u32> {
        let mut out = vec![MAGIC, VERSION, 0, self.next, 0];
        inst(&mut out, OP_CAPABILITY, &[CAPABILITY_SHADER]);
        out.extend(self.imports);
        inst(&mut out, OP_MEMORY_MODEL, &[ADDRESSING_LOGICAL, MEMORY_GLSL450]);
        let mut point = vec![MODEL_GL_COMPUTE, entry];
        point.extend(string_words("main"));
        point.extend_from_slice(inputs);
        inst(&mut out, OP_ENTRY_POINT, &point);
        inst(&mut out, OP_EXECUTION_MODE, &[entry, MODE_LOCAL_SIZE, group, 1, 1]);
        out.extend(self.decorations);
        out.extend(self.globals);
        out.extend(self.functions);
        out
    }
}
