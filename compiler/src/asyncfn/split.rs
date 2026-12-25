// SPDX-License-Identifier: MPL-2.0
//! Cuts a lowered async body into a coroutine. `f` becomes three functions:
//!
//! * `f` (stub): makes the coroutine, runs the body to its first suspension and
//!   returns the future;
//! * `f__coro`: the body. Its `alloca`s live in the coroutine frame, every
//!   suspend point is a `return`, and it starts with a switch on the saved state;
//! * `f__resume`: what the runtime calls to continue.

use super::lower::{take_bodies, Body, CANCELLED, PARK, SUSPEND};
use crate::fir::{Block, BlockId, FTy, Func, Inst, Module, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

// offsets into `Coro` of lib/async/coro.fi (the frame address is at 0)
const STATE_OFFSET: i128 = 8;
const RESULT_OFFSET: i128 = 16;
const FINISHED: i128 = u64::MAX as i128;
const ENTRY: BlockId = 0;

pub(crate) fn run(m: &mut Module) {
    for body in take_bodies() {
        // pruning may have dropped it
        let Some(at) = m.funcs.iter().position(|f| f.name == body.name) else { continue };
        let mut coro = m.funcs[at].clone();
        coro.name = format!("{}__coro", body.name);
        let resume = resume_fn(&coro, &body);
        let frame = transform(&mut coro, &body);
        m.funcs[at] = stub_fn(&coro, &resume.name, &body, frame);
        m.funcs.push(coro);
        m.funcs.push(resume);
    }
}

fn emit_const(f: &mut Func, b: BlockId, ty: FTy, v: i128) -> Val {
    f.push(b, ty, Op::Const(v))
}

fn call(f: &mut Func, b: BlockId, ty: FTy, name: &str, args: Vec<Val>) -> Val {
    f.push(b, ty, Op::Call { name: name.to_string(), args })
}

fn call_void(f: &mut Func, b: BlockId, name: &str, args: Vec<Val>) {
    f.push_void(b, FTy::Void, Op::Call { name: name.to_string(), args });
}

fn offset(f: &mut Func, b: BlockId, base: Val, by: i128) -> Val {
    let off = emit_const(f, b, FTy::I64, by);
    f.push(b, FTy::Ptr, Op::PtrAdd { base, off })
}

/// Zeros for the parameters: past its entry the body reads only its frame.
fn zero_args(f: &mut Func, params: &[FTy]) -> Vec<Val> {
    params.iter().map(|&ty| emit_const(f, ENTRY, ty, 0)).collect()
}

fn resume_fn(coro: &Func, body: &Body) -> Func {
    let mut f = Func::new(&format!("{}__resume", body.name), Vec::new(), FTy::Void);
    let args = zero_args(&mut f, &coro.params);
    call(&mut f, ENTRY, coro.ret, &coro.name, args);
    f.blocks[ENTRY as usize].term = Term::Ret(None);
    f
}

fn stub_fn(coro: &Func, resume: &str, body: &Body, frame: u64) -> Func {
    // the body writes its result through the coroutine, not through `sret`
    let skip = usize::from(body.sret);
    let mut f = Func::new(&body.name, coro.params[skip..].to_vec(), FTy::Ptr);
    f.inline_hint = Some(false);
    let frame_bytes = emit_const(&mut f, ENTRY, FTy::U64, frame as i128);
    let value_bytes = emit_const(&mut f, ENTRY, FTy::U64, body.value_size as i128);
    // the value of `resume` as a Firn `fn()`: the address of its function record
    let entry_point = f.push(ENTRY, FTy::Ptr, Op::FnRef { name: crate::fnval::record_of(resume) });
    let future = call(&mut f, ENTRY, FTy::Ptr, "coro__enter", vec![frame_bytes, value_bytes, entry_point]);
    let mut args = Vec::new();
    if body.sret {
        args.push(emit_const(&mut f, ENTRY, FTy::Ptr, 0));
    }
    args.extend((0..f.params.len()).map(|i| f.param_val(i)));
    call(&mut f, ENTRY, coro.ret, &coro.name, args);
    call_void(&mut f, ENTRY, "coro__leave", vec![future]);
    f.blocks[ENTRY as usize].term = Term::Ret(Some(future));
    f
}

/// What the dispatch block computes; it runs on every entry.
struct Dispatch {
    frame: Val,
    state: Val,
    result: Val,
    used: u64,
}

impl Dispatch {
    fn slot(&mut self, f: &mut Func, size: u64, align: u64) -> (Val, Val) {
        let align = align.max(1);
        self.used = self.used.div_ceil(align) * align;
        let off = emit_const(f, ENTRY, FTy::I64, self.used as i128);
        self.used += size.max(1);
        (self.frame, off)
    }
}

/// Returns the size of the frame.
fn transform(f: &mut Func, body: &Body) -> u64 {
    let start = move_entry(f);
    let co = call(f, ENTRY, FTy::Ptr, "coro__current", Vec::new());
    pass_coroutine(f, co);
    let frame = f.push(ENTRY, FTy::Ptr, Op::Load { addr: co });
    let state = offset(f, ENTRY, co, STATE_OFFSET);
    let result_at = offset(f, ENTRY, co, RESULT_OFFSET);
    let result = f.push(ENTRY, FTy::Ptr, Op::Load { addr: result_at });
    let mut d = Dispatch { frame, state, result, used: 0 };
    frame_allocas(f, start, &mut d);
    if body.sret {
        redirect(f, f.param_val(0), d.result);
    }
    finish_returns(f, body, &d);
    let resume_points = cut_suspends(f, &d);
    keep_across(f, start, &resume_points, &mut d);
    dispatch(f, start, resume_points, &d);
    d.used.div_ceil(16) * 16
}

/// The entry block has to be free for the dispatch code.
fn move_entry(f: &mut Func) -> BlockId {
    let start = f.add_block();
    let entry = &mut f.blocks[ENTRY as usize];
    let insts = std::mem::take(&mut entry.insts);
    let term = std::mem::replace(&mut entry.term, Term::Unset);
    f.blocks[start as usize].insts = insts;
    f.blocks[start as usize].term = term;
    start
}

/// `park` and `cancelled` get the coroutine the dispatch block has loaded, so
/// that an await does not have to ask the thread for it again.
fn pass_coroutine(f: &mut Func, co: Val) {
    for inst in f.blocks.iter_mut().flat_map(|b| b.insts.iter_mut()) {
        let Op::Call { name, args } = &mut inst.op else { continue };
        if name == PARK || name == CANCELLED {
            args.insert(0, co);
        }
    }
}

/// Every `alloca` becomes an address in the frame, under its old value id.
fn frame_allocas(f: &mut Func, start: BlockId, d: &mut Dispatch) {
    let insts = std::mem::take(&mut f.blocks[start as usize].insts);
    let (allocas, rest): (Vec<Inst>, Vec<Inst>) = insts.into_iter().partition(|i| matches!(i.op, Op::Alloca { .. }));
    f.blocks[start as usize].insts = rest;
    for mut inst in allocas {
        let Op::Alloca { size, align } = inst.op else { continue };
        let (base, off) = d.slot(f, size, align);
        inst.op = Op::PtrAdd { base, off };
        f.blocks[ENTRY as usize].insts.push(inst);
    }
}

fn term_uses(t: &mut Term, mut g: impl FnMut(&mut Val)) {
    match t {
        Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } | Term::Ret(Some(v)) => g(v),
        _ => {}
    }
}

fn redirect(f: &mut Func, from: Val, to: Val) {
    for b in f.blocks.iter_mut() {
        for i in b.insts.iter_mut() {
            i.op.for_each_use_mut(|v| if *v == from { *v = to });
        }
        term_uses(&mut b.term, |v| if *v == from { *v = to });
    }
}

/// Before every `return`: deliver the value and mark the coroutine finished.
fn finish_returns(f: &mut Func, body: &Body, d: &Dispatch) {
    for b in 0..f.blocks.len() as BlockId {
        let Term::Ret(value) = f.blocks[b as usize].term.clone() else { continue };
        if let Some(v) = value.filter(|_| !body.sret) {
            let ty = f.val_types[v as usize];
            f.push_void(b, ty, Op::Store { addr: d.result, val: v });
        }
        let done = emit_const(f, b, FTy::U64, FINISHED);
        f.push_void(b, FTy::U64, Op::Store { addr: d.state, val: done });
    }
}

/// Turns every suspend marker into "save the state and return". Yields the
/// blocks to continue in; state `k` (from 1) is the k-th of them.
fn cut_suspends(f: &mut Func, d: &Dispatch) -> Vec<BlockId> {
    let mut points = Vec::new();
    for b in 0..f.blocks.len() as BlockId {
        let block: &mut Block = &mut f.blocks[b as usize];
        let marker = |i: &Inst| matches!(&i.op, Op::Call { name, .. } if name == SUSPEND);
        let Some(at) = block.insts.iter().position(marker) else { continue };
        let Term::Br(next) = block.term else { continue };
        block.insts.remove(at);
        points.push(next);
        let k = emit_const(f, b, FTy::U64, points.len() as i128);
        f.push_void(b, FTy::U64, Op::Store { addr: d.state, val: k });
        let zero = emit_const(f, b, f.ret, 0);
        f.blocks[b as usize].term = Term::Ret(Some(zero));
    }
    points
}

fn uses_of(inst: &Inst) -> Vec<Val> {
    let mut out = Vec::new();
    inst.op.clone().for_each_use_mut(|v| out.push(*v));
    out
}

/// The values that are read after a resume but were made before it.
fn live_at(f: &Func, resume_points: &[BlockId]) -> HashSet<Val> {
    let n = f.blocks.len();
    let mut live: Vec<HashSet<Val>> = vec![HashSet::default(); n];
    let mut changed = true;
    while changed {
        changed = false;
        for b in (1..n).rev() {
            let block = &f.blocks[b];
            let mut now: HashSet<Val> = HashSet::default();
            block.term.for_each_succ(|s| now.extend(live[s as usize].iter().copied()));
            term_uses(&mut block.term.clone(), |v| {
                now.insert(*v);
            });
            for inst in block.insts.iter().rev() {
                if let Some(dst) = inst.dst {
                    now.remove(&dst);
                }
                now.extend(uses_of(inst));
            }
            if now.len() != live[b].len() {
                live[b] = now;
                changed = true;
            }
        }
    }
    let dispatched: HashSet<Val> = f.blocks[ENTRY as usize].insts.iter().filter_map(|i| i.dst).collect();
    resume_points.iter().flat_map(|&p| live[p as usize].iter().copied()).filter(|v| !dispatched.contains(v)).collect()
}

/// Gives each such value a place in the frame: stored where it is made, loaded
/// where it is read.
fn keep_across(f: &mut Func, start: BlockId, resume_points: &[BlockId], d: &mut Dispatch) {
    let mut keep: Vec<Val> = live_at(f, resume_points).into_iter().collect();
    keep.sort_unstable();
    let mut slots: HashMap<Val, Val> = HashMap::default();
    for &v in &keep {
        let size = if f.val_types[v as usize] == FTy::V128 { 16 } else { 8 };
        let (base, off) = d.slot(f, size, size);
        slots.insert(v, f.push(ENTRY, FTy::Ptr, Op::PtrAdd { base, off }));
    }
    if slots.is_empty() {
        return;
    }
    for b in 1..f.blocks.len() as BlockId {
        reload_in(f, b, &slots);
    }
    // a parameter is made by no instruction: save it on the way in
    let mut saved: Vec<Inst> = Vec::new();
    for &v in keep.iter().filter(|&&v| (v as usize) < f.params.len()) {
        let ty = f.val_types[v as usize];
        saved.push(Inst::new(None, ty, Op::Store { addr: slots[&v], val: v }));
    }
    f.blocks[start as usize].insts.splice(0..0, saved);
}

fn load_slot(f: &mut Func, out: &mut Vec<Inst>, like: &Inst, v: Val, addr: Val) -> Val {
    let ty = f.val_types[v as usize];
    let copy = f.new_val_pub(ty);
    out.push(Inst { dst: Some(copy), ty, op: Op::Load { addr }, loc: like.loc });
    copy
}

fn reload_in(f: &mut Func, b: BlockId, slots: &HashMap<Val, Val>) {
    let insts = std::mem::take(&mut f.blocks[b as usize].insts);
    let mut out: Vec<Inst> = Vec::with_capacity(insts.len());
    for mut inst in insts {
        let like = inst.clone();
        let mut fresh: HashMap<Val, Val> = HashMap::default();
        for v in uses_of(&like) {
            if let Some(&addr) = slots.get(&v) {
                fresh.entry(v).or_insert_with(|| load_slot(f, &mut out, &like, v, addr));
            }
        }
        inst.op.for_each_use_mut(|v| *v = fresh.get(v).copied().unwrap_or(*v));
        let made = inst.dst.and_then(|v| slots.get(&v).map(|&addr| (v, addr)));
        let (ty, loc) = (inst.ty, inst.loc);
        out.push(inst);
        if let Some((val, addr)) = made {
            out.push(Inst { dst: None, ty, op: Op::Store { addr, val }, loc });
        }
    }
    let mut term = f.blocks[b as usize].term.clone();
    let mut used = None;
    term_uses(&mut term, |v| used = Some(*v));
    if let Some((v, &addr)) = used.and_then(|v| slots.get(&v).map(|a| (v, a))) {
        let like = Inst::new(None, FTy::Void, Op::Const(0));
        let copy = load_slot(f, &mut out, &like, v, addr);
        term_uses(&mut term, |x| *x = copy);
    }
    f.blocks[b as usize].insts = out;
    f.blocks[b as usize].term = term;
}

fn dispatch(f: &mut Func, start: BlockId, resume_points: Vec<BlockId>, d: &Dispatch) {
    f.blocks[ENTRY as usize].term = if resume_points.is_empty() {
        Term::Br(start)
    } else {
        let val = f.push(ENTRY, FTy::U64, Op::Load { addr: d.state });
        let cases = resume_points.into_iter().zip(1..).map(|(b, k)| (k, b)).collect();
        Term::Switch { val, ty: FTy::U64, cases, default: start }
    };
}
