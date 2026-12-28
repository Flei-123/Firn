// SPDX-License-Identifier: MPL-2.0
//! Per-function parallel driver for the x86-64 code generator.
//!
//! Every function is emitted by a worker into a private `Emitter`. Four kinds
//! of compilation-wide numbering leak into the text, and each one is made
//! local to a function and renumbered when the results are put together in
//! function order:
//!
//!  * `.Lfconst<n>`    float pool (`fpool`)
//!  * `.Lpanicmsg<n>`  panic message table (`panic_rt`)
//!  * `.Lmcpy_*<n>`    copy idiom sites (`memcpy_idiom`)
//!  * `.Lcpuid_*_<n>`  cpuid sequence labels (`simd`)
//!
//! The first occurrence order of the serial run is the concatenation of the
//! per-function first occurrence orders, so the renumbered text is byte
//! identical to the serial one.
//!
//! `FIRN_CODEGEN_THREADS=n` picks the thread count (default: min(8, cores),
//! `1` = the serial loop in `codegen_x86::emit`).

use crate::codegen_x86::{self, Emitter};
use crate::dwarf_info::FnInfo;
use crate::fir::Func;
use crate::fncache::cg_memo::Memo;
use crate::fncache::wire::{wire_struct, Reader, Wire};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const MIN_FUNCS: usize = 32;
const WORKER_STACK: usize = 128 << 20;

pub(crate) struct Emitted {
    pub(crate) text: String,
    /// The sites of the stack table in `text`.
    pub(crate) stack: crate::panic_stack::Function,
    pub(crate) debug_funcs: Vec<FnInfo>,
}

pub(crate) struct Effects {
    pool: Vec<(u64, bool)>,
    msgs: Vec<crate::panic_table::Message>,
    index_used: bool,
    sites: usize,
    cpuid: u64,
}

impl Effects {
    fn begin() {
        crate::fpool::reset();
        crate::panic_table::take_local();
        crate::panic_rt::take_index_used();
        crate::memcpy_idiom::sites_set(0);
        crate::simd::labels_set(0);
    }

    fn collect() -> Effects {
        Effects {
            pool: crate::fpool::take(),
            msgs: crate::panic_table::take_local(),
            index_used: crate::panic_rt::take_index_used(),
            sites: crate::memcpy_idiom::sites_get(),
            cpuid: crate::simd::labels_get(),
        }
    }
}

struct Local {
    emitted: Emitted,
    fx: Effects,
}

struct Ctx {
    target: crate::target::State,
    externs: crate::extfn::Snapshot,
    profile: crate::prof::Profile,
    checked: bool,
    runtime: bool,
    handler: Option<String>,
}

impl Ctx {
    fn capture() -> Ctx {
        Ctx {
            target: crate::target::state(),
            externs: crate::extfn::snapshot(),
            profile: crate::prof::active(),
            checked: crate::checkmode::is_checked(),
            runtime: crate::gc::runtime_active(),
            handler: crate::panic_rt::handler(),
        }
    }

    fn install(&self) {
        crate::target::set_state(self.target);
        crate::extfn::install(&self.externs);
        crate::prof::set_active(self.profile);
        crate::checkmode::set_checked(self.checked);
        crate::gc::runtime_set(self.runtime);
        crate::panic_rt::set_handler(self.handler.clone());
    }
}

fn min_funcs() -> usize {
    std::env::var("FIRN_CODEGEN_MIN_FUNCS").ok().and_then(|v| v.parse().ok()).unwrap_or(MIN_FUNCS)
}

pub(crate) fn enabled(nfuncs: usize) -> bool {
    nfuncs >= min_funcs()
        && !crate::target::windows()
        && matches!(crate::target::active(), crate::target::Target::X86_64)
        // The function cache works on this path only; one thread is enough for it.
        && (crate::parfn::threads_from("FIRN_CODEGEN_THREADS") > 1 || crate::fncache::is_open())
}

/// Does `emit_all` take functions that still have phis? With the function
/// cache only the functions that changed need theirs resolved.
pub(crate) fn resolves_phis(nfuncs: usize) -> bool {
    enabled(nfuncs) && Memo::prepare(false).is_some()
}

fn run_ordered<T, R, F>(items: Vec<T>, order: &[usize], ctx: Option<&Ctx>, work: F) -> Vec<R>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let n = items.len();
    let nthreads = crate::parfn::threads_from("FIRN_CODEGEN_THREADS").min(n).max(1);
    let inputs: Vec<Mutex<Option<T>>> = items.into_iter().map(|t| Mutex::new(Some(t))).collect();
    let outputs: Vec<Mutex<Option<R>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        let mut hs = Vec::new();
        for _ in 0..nthreads {
            let (inputs, outputs, next, work) = (&inputs, &outputs, &next, &work);
            let h = std::thread::Builder::new()
                .stack_size(WORKER_STACK)
                .spawn_scoped(sc, move || {
                    if let Some(c) = ctx {
                        c.install();
                    }
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= order.len() {
                            break;
                        }
                        let i = order[k];
                        let item = inputs[i].lock().unwrap().take().unwrap();
                        let r = work(item);
                        *outputs[i].lock().unwrap() = Some(r);
                    }
                })
                .expect("spawn codegen worker");
            hs.push(h);
        }
        for h in hs {
            if let Err(e) = h.join() {
                std::panic::resume_unwind(e);
            }
        }
    });
    outputs.into_iter().map(|m| m.into_inner().unwrap().unwrap()).collect()
}

pub(crate) fn map_owned<T, R, F>(items: Vec<T>, weights: Vec<usize>, work: F) -> Vec<(R, Effects)>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| weights[b].cmp(&weights[a]).then(a.cmp(&b)));
    let ctx = Ctx::capture();
    run_ordered(items, &order, Some(&ctx), |t| {
        Effects::begin();
        let r = work(t);
        (r, Effects::collect())
    })
}

wire_struct!(Effects { pool, msgs, index_used, sites, cpuid });

/// Cached emissions carry no debug records: `cg_memo` is off when the code
/// generator collects them.
impl Wire for Local {
    fn put(&self, out: &mut Vec<u8>) {
        self.emitted.text.put(out);
        self.emitted.stack.put(out);
        self.fx.put(out);
    }
    fn get(r: &mut Reader) -> Option<Local> {
        let (text, stack) = (Wire::get(r)?, Wire::get(r)?);
        Some(Local { emitted: Emitted { text, stack, debug_funcs: Vec::new() }, fx: Effects::get(r)? })
    }
}

fn emit_one(f: &Func, fsec: bool) -> Result<Local, String> {
    let f = &*crate::phi::eliminated(f)?;
    Effects::begin();
    let mut e = Emitter::fresh();
    if fsec {
        e.raw(&format!(".section .text.{},\"ax\",@progbits", codegen_x86::label(&f.name)));
    }
    codegen_x86::emit_func(&mut e, f)?;
    let stack = crate::panic_stack::read(&e.out, f, crate::target::Arch::X86_64);
    Ok(Local { emitted: Emitted { text: e.out, stack, debug_funcs: e.debug_funcs }, fx: Effects::collect() })
}

struct Shift {
    pool: Vec<usize>,
    msgs: Vec<usize>,
    sites: usize,
    cpuid: u64,
}

impl Shift {
    fn is_identity(&self) -> bool {
        self.sites == 0
            && self.cpuid == 0
            && self.pool.iter().enumerate().all(|(i, g)| i == *g)
            && self.msgs.iter().enumerate().all(|(i, g)| i == *g)
    }
}

const PREFIXES: [(&str, u8); 4] = [(".Lfconst", 0), (".Lpanicmsg", 1), (".Lcpuid_done_", 3), (".Lcpuid_no7_", 3)];

/// The label `text` starts with, if its number counts through the program, and what it counts.
fn counted_label(text: &str) -> Option<(&'static str, u8)> {
    let copies = crate::memcpy_idiom::LABELS.into_iter().map(|label| (label, 2));
    PREFIXES.into_iter().chain(copies).find(|(label, _)| text.starts_with(label))
}

/// Gives the numbers of one function their place in the whole program.
fn relocate(from: Emitted, shift: &Shift) -> Emitted {
    let Emitted { text, mut stack, debug_funcs } = from;
    // (old end, new end) of every number that changed its length
    let mut resized: Vec<(usize, usize)> = Vec::new();
    let text = renumber(&text, shift, &mut resized);
    let (mut next, mut last) = (0, (0, 0));
    stack.follow(|at| {
        while resized.get(next).is_some_and(|r| r.0 <= at) {
            last = resized[next];
            next += 1;
        }
        at - last.0 + last.1
    });
    Emitted { text, stack, debug_funcs }
}

fn renumber(text: &str, shift: &Shift, resized: &mut Vec<(usize, usize)>) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 64);
    let mut last = 0usize;
    let mut from = 0usize;
    while let Some(p) = text[from..].find(".L") {
        let at = from + p;
        from = at + 2;
        let Some((prefix, kind)) = counted_label(&text[at..]) else { continue };
        let digits_at = at + prefix.len();
        let len = text[digits_at..].bytes().take_while(|b| b.is_ascii_digit()).count();
        if len == 0 {
            continue;
        }
        let Ok(n) = text[digits_at..digits_at + len].parse::<usize>() else { continue };
        let new = match kind {
            0 => shift.pool.get(n).copied(),
            1 => shift.msgs.get(n).copied(),
            2 => Some(n + shift.sites),
            _ => Some(n + shift.cpuid as usize),
        };
        let Some(new) = new else { continue };
        out.push_str(&text[last..digits_at]);
        let start = out.len();
        out.push_str(&new.to_string());
        last = digits_at + len;
        if out.len() - start != len {
            resized.push((last, out.len()));
        }
        from = last;
    }
    out.push_str(&text[last..]);
    out
}

pub(crate) fn emit_all(funcs: &[&Func], fsec: bool, pre: Vec<Option<Effects>>) -> Result<Vec<Emitted>, String> {
    let clock = std::time::Instant::now();
    let timings = std::env::var_os("FIRN_STAGE_TIMINGS").is_some();
    let mut order: Vec<usize> = (0..funcs.len()).collect();
    let w: Vec<usize> = funcs.iter().map(|f| crate::parfn::weight(f)).collect();
    order.sort_by(|&a, &b| w[b].cmp(&w[a]).then(a.cmp(&b)));
    let ctx = Ctx::capture();
    let memo = Memo::prepare(fsec);
    let results = run_ordered(funcs.to_vec(), &order, Some(&ctx), |f| match &memo {
        Some(m) => m.emit(b"text", f, || emit_one(f, fsec)),
        None => emit_one(f, fsec),
    });
    let t_emit = clock.elapsed();

    let mut locals: Vec<Local> = Vec::with_capacity(results.len());
    for r in results {
        locals.push(r?);
    }
    let empty = Effects { pool: Vec::new(), msgs: Vec::new(), index_used: false, sites: 0, cpuid: 0 };
    let mut pool_parts: Vec<&[(u64, bool)]> = Vec::with_capacity(locals.len() * 2);
    let mut msg_parts: Vec<&[crate::panic_table::Message]> = Vec::with_capacity(locals.len() * 2);
    let mut fxs: Vec<&Effects> = Vec::with_capacity(locals.len() * 2);
    for (l, p) in locals.iter().zip(&pre) {
        let p = p.as_ref().unwrap_or(&empty);
        for fx in [p, &l.fx] {
            pool_parts.push(fx.pool.as_slice());
            msg_parts.push(fx.msgs.as_slice());
            fxs.push(fx);
        }
    }
    let pool_maps = crate::fpool::merge_all(&pool_parts);
    let msg_maps = crate::panic_table::merge_all(&msg_parts);
    let mut sites = crate::memcpy_idiom::sites_get();
    let mut cpuid = crate::simd::labels_get();
    let mut shifts: Vec<Shift> = Vec::with_capacity(locals.len());
    for (k, fx) in fxs.iter().enumerate() {
        if k % 2 == 1 {
            shifts.push(Shift { pool: pool_maps[k].clone(), msgs: msg_maps[k].clone(), sites, cpuid });
        }
        sites += fx.sites;
        cpuid += fx.cpuid;
        if fx.index_used {
            crate::panic_rt::note_index_site();
        }
    }
    crate::memcpy_idiom::sites_set(sites);
    crate::simd::labels_set(cpuid);
    let t_maps = clock.elapsed();

    let mut done: Vec<Option<Emitted>> = Vec::with_capacity(locals.len());
    let mut pending: Vec<(usize, Emitted, Shift)> = Vec::new();
    for (i, (l, s)) in locals.into_iter().zip(shifts).enumerate() {
        if s.is_identity() {
            done.push(Some(l.emitted));
        } else {
            done.push(None);
            pending.push((i, l.emitted, s));
        }
    }
    if !pending.is_empty() {
        let mut order: Vec<usize> = (0..pending.len()).collect();
        order.sort_by(|&a, &b| pending[b].1.text.len().cmp(&pending[a].1.text.len()).then(a.cmp(&b)));
        let moved = run_ordered(pending, &order, None, |(i, emitted, shift)| (i, relocate(emitted, &shift)));
        for (i, emitted) in moved {
            done[i] = Some(emitted);
        }
    }
    if timings {
        eprintln!(
            "  codegen x86 parallel: emit {:.0} ms, renumber {:.0} ms, relocate {:.0} ms",
            t_emit.as_secs_f64() * 1e3,
            (t_maps - t_emit).as_secs_f64() * 1e3,
            (clock.elapsed() - t_maps).as_secs_f64() * 1e3
        );
    }
    Ok(done.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::FTy;

    #[test]
    fn the_sites_of_the_stack_table_move_with_the_numbers() {
        let text = "f:\n    push rbp\n    mov rbp, rsp\n    lea rdi, [rip+.Lpanicmsg0]\n    call g\n.Lmcpy_big9:\n    call h\n";
        let f = Func::new("f", vec![], FTy::Void);
        crate::checkmode::set_checked(true);
        let stack = crate::panic_stack::read(text, &f, crate::target::Arch::X86_64);
        let emitted = Emitted { text: text.to_string(), stack, debug_funcs: Vec::new() };
        let shift = Shift { pool: vec![], msgs: vec![1234], sites: 5, cpuid: 0 };
        let moved = relocate(emitted, &shift);
        assert!(moved.text.contains(".Lpanicmsg1234") && moved.text.contains(".Lmcpy_big14:"));
        assert_eq!(moved.stack.lines(&moved.text), ["    call g", "    call h"]);
    }

    #[test]
    fn counted_labels_are_renumbered_and_block_labels_are_not() {
        let shift = Shift { pool: vec![7], msgs: vec![], sites: 5, cpuid: 30 };
        let text = "jb .Lmcpy_elem1\n.Lmcpy_block0:\n.Lcpuid_no7_2:\naddsd xmm0, [rip+.Lfconst0]\njmp .Lmcpy_big__bb1\n";
        let moved = renumber(text, &shift, &mut Vec::new());
        assert_eq!(moved, "jb .Lmcpy_elem6\n.Lmcpy_block5:\n.Lcpuid_no7_32:\naddsd xmm0, [rip+.Lfconst7]\njmp .Lmcpy_big__bb1\n");
    }
}
