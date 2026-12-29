// SPDX-License-Identifier: MPL-2.0
//! One function body: its blocks, its local variables and what the names mean.

use super::module::{inst, Scalar};
use super::opcodes::*;
use super::Translator;
use crate::fx::HashMap;

/// What a name stands for inside a function.
#[derive(Clone, Copy)]
pub enum Name {
    /// A `Function` variable.
    Local { var: u32, ty: Scalar },
    /// A pointer parameter of the kernel: a storage buffer.
    Buffer { var: u32, elem: Scalar },
}

/// The jump targets of the innermost loop.
#[derive(Clone, Copy)]
pub struct LoopLabels {
    pub merge: u32,
    pub next: u32,
}

#[derive(Default)]
pub struct Body {
    /// `OpVariable`s have to open the first block, so they are collected apart from the code.
    pub vars: Vec<u32>,
    pub code: Vec<u32>,
    pub scopes: Vec<HashMap<String, Name>>,
    pub loops: Vec<LoopLabels>,
    /// The current block has its terminator already; nothing may follow.
    pub terminated: bool,
    /// The label of the current block (`OpPhi` names its predecessors).
    pub block: u32,
}

impl Body {
    pub fn emit(&mut self, op: u32, operands: &[u32]) {
        inst(&mut self.code, op, operands);
    }

    pub fn terminate(&mut self, op: u32, operands: &[u32]) {
        self.emit(op, operands);
        self.terminated = true;
    }

    pub fn branch(&mut self, to: u32) {
        if !self.terminated {
            self.terminate(OP_BRANCH, &[to]);
        }
    }

    pub fn start_block(&mut self, label: u32) {
        self.emit(OP_LABEL, &[label]);
        self.block = label;
        self.terminated = false;
    }

    pub fn lookup(&self, name: &str) -> Option<Name> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    pub fn bind(&mut self, name: &str, meaning: Name) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), meaning);
        }
    }
}

impl<'a> Translator<'a> {
    /// An instruction with a result: `op type id operands`.
    pub(crate) fn value(&mut self, op: u32, ty: u32, operands: &[u32]) -> u32 {
        let id = self.module.fresh();
        let mut words = vec![ty, id];
        words.extend_from_slice(operands);
        self.body.emit(op, &words);
        id
    }

    pub(crate) fn load(&mut self, ty: Scalar, pointer: u32) -> u32 {
        let t = self.module.scalar(ty);
        self.value(OP_LOAD, t, &[pointer])
    }

    pub(crate) fn store(&mut self, pointer: u32, value: u32) {
        self.body.emit(OP_STORE, &[pointer, value]);
    }

    /// A new variable of the function, bound to `name` and holding `value`.
    pub(crate) fn declare(&mut self, name: &str, ty: Scalar, value: u32) -> u32 {
        let target = self.module.scalar(ty);
        let ptr = self.module.pointer(STORAGE_FUNCTION, target);
        let var = self.module.fresh();
        inst(&mut self.body.vars, OP_VARIABLE, &[ptr, var, STORAGE_FUNCTION]);
        self.store(var, value);
        self.body.bind(name, Name::Local { var, ty });
        var
    }
}
