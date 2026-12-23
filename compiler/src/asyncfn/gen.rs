// SPDX-License-Identifier: MPL-2.0
//! The state machine as Firn source text: frame struct, entry function,
//! driver and one function per state. User code enters it as syntax trees,
//! through the `__splice`, `__x` and `__jump` placeholders.

use super::cfg::{Bind, Graph, State, Take, Term};
use super::ty_text;
use crate::ast::{Param, TypeExpr};
use std::fmt::Write;

pub(super) struct Machine<'a> {
    pub name: &'a str,
    pub ret: String,
    pub graph: &'a Graph,
    pub framed: &'a [bool],
    pub fields: &'a [(String, TypeExpr)],
}

impl Machine<'_> {
    fn frame(&self) -> String {
        format!("__af_{}_fr", self.name)
    }

    pub(super) fn jump_fn(&self, id: usize) -> String {
        format!("__af_{}_j{}", self.name, id)
    }

    pub(super) fn source(&self, params: &[Param]) -> String {
        let mut s = String::new();
        self.frame_struct(&mut s);
        self.entry(&mut s, params);
        self.driver(&mut s);
        let live = reachable(self.graph);
        for (k, st) in self.graph.states.iter().enumerate() {
            self.state_fn(&mut s, k, st, live[k]);
        }
        for (id, j) in self.graph.jumps.iter().enumerate() {
            self.fn_head(&mut s, &self.jump_fn(id));
            self.leave(&mut s, &j.scope, j.target);
            s.push_str("}\n");
        }
        s
    }

    fn frame_struct(&self, s: &mut String) {
        let ret = &self.ret;
        let _ = write!(s, "struct {} {{\n    __state: i32,\n    __moved: bool,\n    __fut: *mut Fut[{ret}],\n    __slot: {ret},\n", self.frame());
        for (j, t) in self.graph.slots.iter().enumerate() {
            let _ = writeln!(s, "    __s{}: *mut Fut[{}],", j, ty_text(t));
        }
        for (name, ty) in self.fields {
            let _ = writeln!(s, "    {}: {},", name, ty_text(ty));
        }
        s.push_str("}\n");
    }

    fn entry(&self, s: &mut String, params: &[Param]) {
        let (fr, ret) = (self.frame(), &self.ret);
        let list: Vec<String> = params.iter().map(|p| format!("{}: {}", p.name, ty_text(&p.ty))).collect();
        let _ = write!(s, "fn {}({}) -> *mut Fut[{ret}] {{\n    let __fr: *mut {fr} = fut_frame_new[{fr}]()\n", self.name, list.join(", "));
        let _ = write!(s, "    let __f: *mut Fut[{ret}] = fut_new[{ret}]()\n    (*__fr).__fut = __f\n");
        for p in params {
            let _ = writeln!(s, "    (*__fr).{} = {}", p.name, p.name);
        }
        let _ = write!(s, "    __af_{}_run(__fr as u64)\n    return __f\n}}\n", self.name);
    }

    fn driver(&self, s: &mut String) {
        let (name, fr, ret) = (self.name, self.frame(), &self.ret);
        let _ = write!(s, "fn __af_{name}_run(ud: u64) {{\n    let __fr: *mut {fr} = ud as *mut {fr}\n    while true {{\n        let __st: i32 = (*__fr).__state\n        (*__fr).__moved = false\n");
        for (k, st) in self.graph.states.iter().enumerate() {
            let _ = writeln!(s, "        if __st == {k} {{");
            if let Some(Take { ty, slot, .. }) = &st.take {
                let t = ty_text(ty);
                let _ = write!(s, "            if !fut_ready[{t}]((*__fr).__s{slot}) {{\n                fut_wait[{t}]((*__fr).__s{slot}, __af_{name}_run, ud)\n                return\n            }}\n");
            }
            let _ = write!(s, "            let __r: {ret} = __af_{name}_s{k}(__fr)\n            if !(*__fr).__moved {{\n                let __f: *mut Fut[{ret}] = (*__fr).__fut\n                fut_frame_free[{fr}](__fr)\n                fut_set[{ret}](__f, __r)\n                return\n            }}\n            continue\n        }}\n");
        }
        s.push_str("    }\n}\n");
    }

    fn fn_head(&self, s: &mut String, name: &str) {
        let _ = writeln!(s, "fn {}(__fr: *mut {}) -> {} {{", name, self.frame(), self.ret);
    }

    fn state_fn(&self, s: &mut String, k: usize, st: &State, live: bool) {
        self.fn_head(s, &format!("__af_{}_s{}", self.name, k));
        for l in st.visible.iter().filter(|&&id| self.framed[id]).map(|&id| &self.graph.locals[id]) {
            let kw = if l.mutable { "var" } else { "let" };
            let ty = l.ty.as_ref().map(ty_text).unwrap_or_default();
            let _ = writeln!(s, "    {} {}: {} = (*__fr).{}", kw, l.name, ty, l.name);
        }
        if let Some(take) = &st.take {
            take_value(s, k, take);
        }
        let _ = writeln!(s, "    __splice_{}()", k);
        let scope: Vec<usize> = st.visible.iter().chain(&st.declared).copied().collect();
        match &st.term {
            Term::End => {}
            Term::Goto(next) => self.leave(s, &scope, *next),
            Term::Await { slot, next, .. } => {
                self.store(s, &scope);
                let _ = writeln!(s, "    (*__fr).__s{} = __x{}", slot, k);
                switch_to(s, *next);
            }
            Term::Branch { then, els, .. } => {
                let _ = write!(s, "    let __cond: bool = __x{}\n    if __cond {{\n", k);
                self.leave(s, &scope, *then);
                s.push_str("    }\n");
                self.leave(s, &scope, *els);
            }
        }
        if !live {
            s.push_str("    return (*__fr).__slot\n");
        }
        s.push_str("}\n");
    }

    fn store(&self, s: &mut String, scope: &[usize]) {
        for &id in scope.iter().filter(|&&id| self.framed[id]) {
            let n = &self.graph.locals[id].name;
            let _ = writeln!(s, "    (*__fr).{} = {}", n, n);
        }
    }

    fn leave(&self, s: &mut String, scope: &[usize], target: usize) {
        self.store(s, scope);
        switch_to(s, target);
    }
}

fn switch_to(s: &mut String, target: usize) {
    let _ = write!(s, "    (*__fr).__state = {}\n    (*__fr).__moved = true\n    return (*__fr).__slot\n", target);
}

fn take_value(s: &mut String, k: usize, take: &Take) {
    let t = ty_text(&take.ty);
    let value = format!("fut_take[{}]((*__fr).__s{})", t, take.slot);
    let _ = match &take.bind {
        Bind::Let { name, mutable } => {
            let kw = if *mutable { "var" } else { "let" };
            writeln!(s, "    {} {}: {} = {}", kw, name, t, value)
        }
        Bind::Assign(_) => write!(s, "    let __bv: {} = {}\n    __splice_b{}()\n", t, value, k),
        Bind::Discard => writeln!(s, "    fut_discard[{}]((*__fr).__s{})", t, take.slot),
        Bind::Return => writeln!(s, "    return {}", value),
    };
}

fn reachable(g: &Graph) -> Vec<bool> {
    let mut seen = vec![false; g.states.len()];
    let mut todo = vec![0];
    while let Some(k) = todo.pop() {
        if std::mem::replace(&mut seen[k], true) {
            continue;
        }
        let st = &g.states[k];
        match &st.term {
            Term::End => {}
            Term::Goto(n) | Term::Await { next: n, .. } => todo.push(*n),
            Term::Branch { then, els, .. } => todo.extend([*then, *els]),
        }
        todo.extend(st.jumps.iter().map(|&j| g.jumps[j].target));
    }
    seen
}
