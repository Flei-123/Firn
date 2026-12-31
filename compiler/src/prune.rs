// SPDX-License-Identifier: MPL-2.0
//! **Dead code pruning on FIR**: only what the program can reach is compiled.
//!
//! A `hello` pulls in ~840 functions (collector, runtime, std) and reaches 9.
//! The pass runs twice for every hosted executable:
//!
//! * lowering starts at the roots and follows references (`lower_reach`), so
//!   the optimizer never sees the rest of the imported modules;
//! * [`before_codegen`] runs once more after the optimizer, when inlining and
//!   the ownership pass have made more functions unreachable. Codegen creates
//!   the panic table, so the table holds messages of live functions only; the
//!   statics nobody addresses any more are dropped in the same step. A collector
//!   whose state block no live function touches is not set up at all.
//!
//! Roots: `main`, interrupt handlers, exports, the names the start code calls
//! and the targets of all method tables. Edges: `call`, `fnref`, the thread
//! entry of a spawn and the labels an inline asm template names.
//!
//! A reference this pass cannot see is an undefined symbol at link time, never
//! a silent difference. `FIRN_KEEP_ALL=1` switches it off (`tools/prune_compare.sh`).

use crate::fir::{Func, Module, Op};
use crate::fx::{HashMap, HashSet};

fn keep_all() -> bool {
    std::env::var("FIRN_KEEP_ALL").map(|v| v == "1").unwrap_or(false)
}

/// Identifiers of an assembler text (a template names `_F0.symbol` labels).
pub(crate) fn idents(text: &str, mut each: impl FnMut(&str)) {
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'$';
    let mut i = 0usize;
    while i < b.len() {
        if word(b[i]) {
            let st = i;
            while i < b.len() && word(b[i]) {
                i += 1;
            }
            each(&text[st..i]);
        } else {
            i += 1;
        }
    }
}

/// The functions that `f` can reach directly: `call`, `fnref`, the thread
/// entry of a spawn and the labels an inline asm template names.
pub fn direct_refs(
    f: &Func,
    by_name: &dyn Fn(&str) -> Option<usize>,
    by_label: &dyn Fn(&str) -> Option<usize>,
    out: &mut Vec<usize>,
) {
    for b in &f.blocks {
        for ins in &b.insts {
            match &ins.op {
                Op::Call { name, .. } | Op::FnRef { name } => {
                    if let Some(j) = by_name(name.as_str()) {
                        out.push(j);
                    }
                }
                // the spawn sequence calls the thread entry by name
                Op::ThreadSpawn { .. } => {
                    if let Some(j) = by_name(crate::thread::ENTRY) {
                        out.push(j);
                    }
                }
                Op::Asm { template, .. } => idents(template, |s| {
                    if let Some(j) = by_label(s) {
                        out.push(j);
                    }
                }),
                _ => {}
            }
        }
    }
}

/// Names every stage starts from, besides `main`, the interrupt handlers and
/// the exports: what the start code and the backends call by name, the panic
/// handler and the targets of all method tables.
pub fn root_names() -> Vec<String> {
    let mut named: Vec<String> = vec![crate::gc::FN_INIT.to_string()];
    if crate::target::windows() {
        named.extend([crate::win_seam::INIT_FN, crate::win_seam::ARGV_FN, crate::win_seam::SYSCALL_FN].map(String::from));
    }
    if let Some(h) = crate::panic_rt::handler() {
        named.push(h);
    }
    named.extend(crate::iface::table_targets());
    named
}

/// Is `name` a root of its own (`main` and the exports)?
pub fn is_entry(name: &str) -> bool {
    name == "main" || crate::extfn::export_link_name(name).is_some()
}

/// Is the pruning allowed for this compilation? Hosted programs only: the
/// entry points of a kernel and of an object file are named by linker scripts
/// and foreign code the compiler never sees.
pub fn applicable(only_object: bool, program: bool) -> bool {
    program && !only_object && !crate::prof::is_kernel() && !crate::target::active().is_freestanding() && !keep_all()
}

/// What a reference in a body can mean: a function name, or the symbol an inline
/// assembler template writes out.
pub(crate) struct Names<'a> {
    by_name: HashMap<&'a str, usize>,
    /// Empty when no function has inline assembler: making a symbol for every
    /// function costs more than the whole walk.
    by_label: HashMap<String, usize>,
}

impl<'a> Names<'a> {
    pub(crate) fn new(funcs: &'a [Func]) -> Names<'a> {
        let has_asm = |f: &Func| f.blocks.iter().flat_map(|b| &b.insts).any(|i| matches!(i.op, Op::Asm { .. }));
        let wants_labels = crate::parfn::map_slice(funcs, has_asm).contains(&true);
        // Symbols come from thread local tables: made on this thread only.
        let labels = funcs.iter().enumerate().filter(|_| wants_labels);
        Names {
            by_name: funcs.iter().enumerate().map(|(i, f)| (f.name.as_str(), i)).collect(),
            by_label: labels.map(|(i, f)| (crate::codegen_x86::label(&f.name), i)).collect(),
        }
    }

    pub(crate) fn by_label(&self, label: &str) -> Option<usize> {
        self.by_label.get(label).copied()
    }

    fn refs(&self, f: &Func, out: &mut Vec<usize>) {
        direct_refs(f, &|n| self.by_name.get(n).copied(), &|n| self.by_label(n), out);
    }
}

/// `alternatives`: second bodies of functions; codegen picks one of the two
/// (frame budget of recursive callers), so both keep their callees alive.
fn reachable(m: &Module, alternatives: &[&HashMap<String, Func>], named: &[String]) -> Vec<bool> {
    let names = Names::new(&m.funcs);
    // Every build walks every body here, so on several threads; only the search is serial.
    let edges = crate::parfn::map_slice(&m.funcs, |f| {
        let mut out = Vec::new();
        names.refs(f, &mut out);
        out
    });
    let mut stack: Vec<usize> = m
        .funcs
        .iter()
        .enumerate()
        .filter(|(_, f)| f.interrupt || is_entry(&f.name))
        .map(|(i, _)| i)
        .collect();
    stack.extend(named.iter().filter_map(|s| names.by_name.get(s.as_str()).copied()));
    let mut keep = vec![false; m.funcs.len()];
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut keep[i], true) {
            continue;
        }
        stack.extend_from_slice(&edges[i]);
        for alt in alternatives.iter().filter_map(|a| a.get(&m.funcs[i].name)) {
            names.refs(alt, &mut stack);
        }
    }
    keep
}

fn touches_collector(m: &Module, alternatives: &[&HashMap<String, Func>], keep: &[bool]) -> bool {
    let kept = m.funcs.iter().zip(keep).filter(|(_, k)| **k).map(|(f, _)| f);
    kept.flat_map(|f| std::iter::once(f).chain(alternatives.iter().filter_map(|a| a.get(&f.name))))
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.insts)
        .any(|i| matches!(i.op, Op::GcAddr { .. }))
}

/// Which functions survive? The collector is linked in on the look of the
/// source text alone (`gc::source_needs_gc`); it is retired when nothing but
/// its own set-up would touch the state block (every closure stays in the
/// frame, say). Shared objects set up lazily from outside and keep it.
fn live_functions(m: &Module, alternatives: &[&HashMap<String, Func>]) -> Vec<bool> {
    let mut named = root_names();
    if crate::gc::runtime_active() && !crate::target::shared() {
        named.retain(|n| n != crate::gc::FN_INIT);
        let keep = reachable(m, alternatives, &named);
        if !touches_collector(m, alternatives, &keep) {
            crate::gc::runtime_retire();
            return keep;
        }
        named.push(crate::gc::FN_INIT.to_string());
    }
    reachable(m, alternatives, &named)
}

/// One flag per function: does anything the program starts from still reach it?
pub(crate) fn reachable_functions(m: &Module) -> Vec<bool> {
    let mut named = root_names();
    named.extend(crate::own::fir::root_names());
    reachable(m, &[], &named)
}

/// The same for a module that is put together from an earlier build
/// (`rebuild/`): keeps what `lower_reach` would have lowered.
pub(crate) fn before_optimizer(m: &mut Module, exists: impl Fn(&str) -> bool) -> Result<(), &'static str> {
    let mut named = root_names();
    let mut keep = reachable(m, &[], &named);
    if m.funcs.iter().zip(&keep).any(|(f, k)| *k && crate::own::fir::wants_runtime(f)) {
        let runtime = crate::own::fir::root_names();
        let here: HashSet<&str> = m.funcs.iter().map(|f| f.name.as_str()).collect();
        if runtime.iter().any(|r| exists(r) && !here.contains(r.as_str())) {
            return Err("the change needs the ownership runtime");
        }
        named.extend(runtime);
        keep = reachable(m, &[], &named);
    }
    let mut flags = keep.iter();
    m.funcs.retain(|_| *flags.next().unwrap_or(&true));
    Ok(())
}

fn retain_data(m: &Module, alternatives: &[&HashMap<String, Func>]) {
    let mut records: HashSet<&str> = HashSet::default();
    let mut statics: HashSet<&str> = HashSet::default();
    let mut labels: HashSet<String> = HashSet::default();
    let bodies = m.funcs.iter().chain(alternatives.iter().flat_map(|a| a.values()));
    for ins in bodies.flat_map(|f| &f.blocks).flat_map(|b| &b.insts) {
        match &ins.op {
            Op::FnRef { name } => {
                records.insert(name);
            }
            Op::GlobalAddr { name } => {
                statics.insert(name);
            }
            Op::Asm { template, .. } => idents(template, |s| {
                labels.insert(s.to_string());
            }),
            _ => {}
        }
    }
    crate::fnval::retain_records(|k| records.contains(k));
    crate::statics::retain(|k| statics.contains(k) || labels.contains(&crate::statics::label_of(k)));
}

/// Removes what became unreachable in the optimizer; returns how many
/// functions were dropped.
pub fn before_codegen(m: &mut Module) -> usize {
    let originals = crate::inline::rec_originals_take();
    let small = crate::inline::rec_small_take();
    let keep = live_functions(m, &[&originals, &small]);
    let mut flags = keep.iter();
    m.funcs.retain(|_| *flags.next().unwrap_or(&true));
    retain_data(m, &[&originals, &small]);
    crate::inline::rec_originals_put(originals);
    crate::inline::rec_small_put(small);
    keep.iter().filter(|k| !**k).count()
}

#[cfg(test)]
#[path = "prune_tests.rs"]
mod tests;
