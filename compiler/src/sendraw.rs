// SPDX-License-Identifier: MPL-2.0
//! The raw pointer side of the send check: what carries a raw pointer may only
//! reach a thread through an explicit `unsafe` hand-over (docs/SAFETY.md, N17).
//!
//! Twin: `lib/firnc1/sendraw.fi`.

use crate::ast::Program;
use crate::fx::HashSet;
use crate::gc;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};
use std::sync::Mutex;

const MAX_DEPTH: u32 = 32;

/// Calls the type check saw inside `unsafe`, by expression id.
static UNSAFE_CALLS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub(crate) fn note_unsafe_call(id: u32) {
    UNSAFE_CALLS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::default).insert(id);
}

pub(crate) fn is_unsafe_call(id: u32) -> bool {
    UNSAFE_CALLS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&id))
}

pub(crate) struct RawTypes<'a> {
    tcx: &'a TypeCtx,
    own_structs: HashSet<&'a str>,
}

impl<'a> RawTypes<'a> {
    pub(crate) fn new(ck: &'a Checker<'a>, prog: &'a Program) -> Self {
        let own = prog.structs.iter().filter(|s| crate::unsafety::is_user_file(s.span.file));
        RawTypes { tcx: &ck.tcx, own_structs: own.map(|s| s.name.as_str()).collect() }
    }

    fn is_own(&self, name: &str) -> bool {
        self.own_structs.contains(name) || name.split_once("__").is_some_and(|(base, _)| self.own_structs.contains(base))
    }

    pub(crate) fn holds_raw(&self, t: &Type) -> bool {
        self.walk(t, 0)
    }

    fn walk(&self, t: &Type, depth: u32) -> bool {
        if depth > MAX_DEPTH || gc::is_gc_ref(t) {
            return false;
        }
        match t {
            Type::Ptr { .. } => true,
            Type::Array(inner, _) => self.walk(inner, depth + 1),
            Type::Struct(i) => {
                let Some(s) = self.tcx.structs.get(*i) else { return false };
                let own = self.is_own(&s.name);
                s.fields.iter().any(|f| match &f.ty {
                    // A library type answers for its own pointer, not for what the caller put behind it.
                    Type::Ptr { inner, .. } if !own => self.walk(inner, depth + 1),
                    ty => self.walk(ty, depth + 1),
                })
            }
            _ => false,
        }
    }
}
