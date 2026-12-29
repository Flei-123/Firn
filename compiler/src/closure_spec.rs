// SPDX-License-Identifier: MPL-2.0
//! Known function values are called directly (r673).
//!
//! `v.map(|x| x * k)` calls its closure through the record, once per element, and no inliner can
//! look through that. Where the record is known at the call site, the callee gets a copy for
//! exactly this function: inside it `load [%f]; calli` becomes a plain call, which the ordinary
//! inliner then takes. The same holds for named functions (`v.sort_by(less)`).
//!
//! A value is a known record when it is `fnref @X`, a frame record filled with the code address
//! of `@X` (`fnval::fill_record`), or a parameter of a copy made for `@X`.

use crate::fir::{FTy, Func, Inst, Module, Op, Val};
use crate::fx::HashMap;

/// A callee above this size gains little from saving one indirect call per round.
const MAX_CALLEE_INSTS: usize = 400;
/// The copies together may grow the module by at most this many instructions.
const MAX_GROWTH: usize = 40_000;

/// Parameter index -> function whose record it is.
type Known = Vec<(usize, String)>;

struct Pass {
    index: HashMap<String, usize>,
    /// name of a copy -> what is known about its parameters
    known: HashMap<String, Known>,
    grown: usize,
}

/// Runs on cleaned up bodies (values in SSA form). Returns the changed and new functions.
pub(crate) fn run(m: &mut Module) -> Vec<usize> {
    let mut pass = Pass::new(m);
    let mut changed = Vec::new();
    let mut i = 0;
    // a copy is appended and gets its own turn: it may hand the closure on
    while i < m.funcs.len() {
        if pass.function(m, i) {
            changed.push(i);
        }
        i += 1;
    }
    changed
}

/// Direct calls only, no copies: inlining puts a record next to the loop that calls it.
pub(crate) fn devirtualize(m: &mut Module) -> Vec<usize> {
    let pass = Pass::new(m);
    let mut changed = Vec::new();
    for fi in 0..m.funcs.len() {
        let records = pass.records(&m.funcs[fi]);
        if !records.is_empty() && pass.call_directly(m, fi, &records) {
            changed.push(fi);
        }
    }
    changed
}

impl Pass {
    fn new(m: &Module) -> Pass {
        let index = m.funcs.iter().enumerate().map(|(i, f)| (f.name.clone(), i)).collect();
        Pass { index, known: HashMap::default(), grown: 0 }
    }

    fn function(&mut self, m: &mut Module, fi: usize) -> bool {
        let records = self.records(&m.funcs[fi]);
        if records.is_empty() {
            return false;
        }
        let mut changed = self.call_directly(m, fi, &records);
        for (bi, ii) in call_sites(&m.funcs[fi]) {
            let Op::Call { name, args } = &m.funcs[fi].blocks[bi].insts[ii].op else { continue };
            let is_known = |(i, a): (usize, &Val)| records.get(a).map(|x| (i, x.clone()));
            let known: Known = args.iter().enumerate().filter_map(is_known).collect();
            let name = name.clone();
            let Some(copy) = self.copy_for(m, &name, known) else { continue };
            if let Op::Call { name, .. } = &mut m.funcs[fi].blocks[bi].insts[ii].op {
                *name = copy;
                changed = true;
            }
        }
        changed
    }

    /// Every value of `f` that is the record of a known function of this module.
    fn records(&self, f: &Func) -> HashMap<Val, String> {
        let mut out: HashMap<Val, String> = HashMap::default();
        for (i, x) in self.known.get(&f.name).into_iter().flatten() {
            out.insert(f.param_val(*i), x.clone());
        }
        for i in instructions(f) {
            if let (Some(d), Op::FnRef { name }) = (i.dst, &i.op) {
                if self.index.contains_key(name) && !behind_thunk(name) {
                    out.insert(d, name.clone());
                }
            }
        }
        if !out.is_empty() {
            out.extend(frame_records(f, &out));
        }
        out
    }

    /// `load [record]; calli` -> `call`.
    fn call_directly(&self, m: &mut Module, fi: usize, records: &HashMap<Val, String>) -> bool {
        let codes = code_addresses(&m.funcs[fi], records);
        let mut changed = false;
        for (bi, ii) in call_sites(&m.funcs[fi]) {
            let Op::CallIndirect { target, args } = &m.funcs[fi].blocks[bi].insts[ii].op else { continue };
            let Some(x) = codes.get(target) else { continue };
            // the record travels as the last argument; a named function does not have it
            let arity = m.funcs[self.index[x]].params.len();
            if arity != args.len() && arity + 1 != args.len() {
                continue;
            }
            let op = Op::Call { name: x.clone(), args: args[..arity].to_vec() };
            m.funcs[fi].blocks[bi].insts[ii].op = op;
            changed = true;
        }
        changed
    }

    /// The copy of `name` for these known parameters, made on first use.
    fn copy_for(&mut self, m: &mut Module, name: &str, mut known: Known) -> Option<String> {
        let gi = *self.index.get(name)?;
        // parameters the function already knows (a copy that calls itself) are part of its name
        let used = called_params(&m.funcs[gi]);
        known.retain(|(i, _)| used.contains(i));
        if known.is_empty() || self.known.contains_key(name) || !copyable(&m.funcs[gi]) {
            return None;
        }
        let mut copy = name.to_string();
        for (i, x) in &known {
            copy.push_str(&format!("#{}#{}", i, x));
        }
        if self.index.contains_key(&copy) {
            return Some(copy);
        }
        let size = m.funcs[gi].inst_count();
        if self.grown + size > MAX_GROWTH {
            return None;
        }
        self.grown += size;
        let mut f = m.funcs[gi].clone();
        f.name = copy.clone();
        // nothing writes a record after it was filled, so no store in the body can change it
        let records: Vec<Val> = known.iter().map(|(i, _)| f.param_val(*i)).collect();
        f.noalias.extend(records);
        self.index.insert(copy.clone(), m.funcs.len());
        self.known.insert(copy.clone(), known);
        m.funcs.push(f);
        Some(copy)
    }
}

fn instructions(f: &Func) -> impl Iterator<Item = &Inst> {
    f.blocks.iter().flat_map(|b| &b.insts)
}

fn call_sites(f: &Func) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            if matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. }) {
                out.push((bi, ii));
            }
        }
    }
    out
}

/// On Windows the record of a callback points at a thunk with another calling convention.
fn behind_thunk(name: &str) -> bool {
    crate::target::windows() && crate::win::is_callback(name).is_some()
}

/// Values loaded from word 0 of a known record.
fn code_addresses(f: &Func, records: &HashMap<Val, String>) -> HashMap<Val, String> {
    let mut out: HashMap<Val, String> = HashMap::default();
    for i in instructions(f) {
        if let (Some(d), Op::Load { addr }) = (i.dst, &i.op) {
            if let Some(x) = records.get(addr) {
                out.insert(d, x.clone());
            }
        }
    }
    out
}

/// Frame slots whose word 0 receives exactly one code address. Only the filling of a closure
/// record stores a code address; a `fn(..)` value in a variable is the address of a record.
fn frame_records(f: &Func, records: &HashMap<Val, String>) -> Vec<(Val, String)> {
    let codes = code_addresses(f, records);
    let mut slots: HashMap<Val, Option<&String>> = HashMap::default();
    for i in instructions(f) {
        if let (Some(d), Op::Alloca { .. }) = (i.dst, &i.op) {
            slots.insert(d, None);
        }
    }
    let mut stores: HashMap<Val, usize> = HashMap::default();
    for i in instructions(f) {
        if let Op::Store { addr, val } = &i.op {
            if let Some(slot) = slots.get_mut(addr) {
                *slot = codes.get(val);
                *stores.entry(*addr).or_default() += 1;
            }
        }
    }
    let once = |(v, x): (Val, Option<&String>)| x.filter(|_| stores[&v] == 1).map(|x| (v, x.clone()));
    slots.into_iter().filter_map(once).collect()
}

/// Parameters of type `fn(..)` the body calls or hands to another function.
fn called_params(f: &Func) -> Vec<usize> {
    let n = f.params.len() as Val;
    let mut loaded: HashMap<Val, Val> = HashMap::default();
    for i in instructions(f) {
        if let (Some(d), Op::Load { addr }) = (i.dst, &i.op) {
            if *addr < n {
                loaded.insert(d, *addr);
            }
        }
    }
    let mut out: Vec<usize> = Vec::new();
    for i in instructions(f) {
        match &i.op {
            Op::CallIndirect { target, .. } => out.extend(loaded.get(target).map(|p| *p as usize)),
            Op::Call { args, .. } => out.extend(args.iter().filter(|a| **a < n).map(|a| *a as usize)),
            _ => {}
        }
    }
    out.retain(|i| f.params[*i] == FTy::Ptr);
    out
}

fn copyable(f: &Func) -> bool {
    crate::inline::allowed_at_all(f)
        && f.inline_hint != Some(false)
        && crate::extfn::export_link_name(&f.name).is_none()
        && f.inst_count() <= MAX_CALLEE_INSTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::Term;

    /// `fn apply(f, x) { return f(x) }`
    fn apply() -> Func {
        let mut f = Func::new("apply", vec![FTy::Ptr, FTy::I64], FTy::I64);
        let b = f.entry();
        let code = f.push(b, FTy::Ptr, Op::Load { addr: 0 });
        let r = f.push(b, FTy::I64, Op::CallIndirect { target: code, args: vec![1, 0] });
        f.set_term(b, Term::Ret(Some(r)));
        f
    }

    /// Calls `apply` with a frame record whose word 0 is written `stores` times.
    fn caller(stores: usize) -> Func {
        let mut f = Func::new("caller", vec![FTy::I64], FTy::I64);
        let b = f.entry();
        let rec = f.push(b, FTy::Ptr, Op::Alloca { size: 16, align: 8 });
        for _ in 0..stores {
            let r = f.push(b, FTy::Ptr, Op::FnRef { name: "__closure#0".to_string() });
            let code = f.push(b, FTy::Ptr, Op::Load { addr: r });
            f.push_void(b, FTy::Ptr, Op::Store { addr: rec, val: code });
        }
        let r = f.push(b, FTy::I64, Op::Call { name: "apply".to_string(), args: vec![rec, 0] });
        f.set_term(b, Term::Ret(Some(r)));
        f
    }

    fn module(stores: usize) -> Module {
        let closure = Func::new("__closure#0", vec![FTy::I64, FTy::Ptr], FTy::I64);
        let mut m = Module::default();
        m.funcs = vec![apply(), caller(stores), closure];
        m
    }

    fn calls(f: &Func) -> Vec<String> {
        let name = |i: &Inst| match &i.op {
            Op::Call { name, .. } => Some(name.clone()),
            Op::CallIndirect { .. } => Some("indirect".to_string()),
            _ => None,
        };
        instructions(f).filter_map(name).collect()
    }

    #[test]
    fn known_record_makes_a_direct_copy() {
        let mut m = module(1);
        assert_eq!(run(&mut m), [1, 3]);
        assert_eq!(calls(&m.funcs[0]), ["indirect"]);
        assert_eq!(calls(&m.funcs[1]), ["apply#0#__closure#0"]);
        assert_eq!(calls(&m.funcs[3]), ["__closure#0"]);
    }

    #[test]
    fn ambiguous_record_stays_indirect() {
        let mut m = module(2);
        assert!(run(&mut m).is_empty());
        assert_eq!(m.funcs.len(), 3);
    }
}
