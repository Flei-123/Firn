// SPDX-License-Identifier: MPL-2.0
//! Inlining (embedding function bodies) with a size heuristic.
//!
//! How it works: an `Op::Call` to a function present in the same
//! `fir::Module` is replaced by a copy of its body.
//!
//!  * The calling block is **split** at the call site; the body of the
//!    called function is inserted between as a block group of its own.
//!  * FIR knows no phi nodes. The return value therefore travels through an
//!    `alloca` in the entry block of the caller: every `ret v` of the body
//!    becomes `store slot, v` + `br <continuation>`, and the original result
//!    value is defined at the start of the continuation with `load slot`.
//!    Given exactly one `ret`, `mem2reg` (alloca written once) resolves this
//!    detour straight away again.
//!  * `alloca`s of the body move to the entry block of the caller
//!    (FIR invariant: all `alloca` stand in `bb0`).
//!
//! **Module boundaries:** the module system compiles all `.fi` files into ONE
//! `fir::Module` (separate compilation, shared module). Every call of an
//! imported function is therefore just as visible to this pass as a local
//! one — inlining works across module boundaries.
//!
//! Heuristic (deliberately conservative, so that compile time and code size
//! do not explode):
//!  * body at most `MAX_CALLEE_INSTS` instructions,
//!    blocks at most `MAX_CALLEE_BLOCKS`.
//!  * caller at most `MAX_CALLER_INSTS` instructions (stop after that).
//!  * no recursion: if the called function can reach the caller again
//!    through the call graph, nothing is embedded.
//!  * functions with `secret` values or `#[constant_time]` stay outside
//!    (SPEC §9: the check in the code generator works per function).
//!  * at most `MAX_INLINES` embeddings per module.

use crate::fir::{FTy, Func, Inst, Module, Op, Term, Val};
use crate::fx::HashMap;
use crate::inline_local::{Budget, Policy};

const MAX_CALLEE_INSTS: usize = 40;
const MAX_CALLEE_BLOCKS: usize = 8;
/// Upper bound for the CALLER. It protects compile time and code size — but
/// it must not lock out the hottest function of the program.
///
///
/// MEASURED (14.08.2026): the HTML5 tokenizer `tokenizer__tokenize` has 4.139
/// FIR instructions. With the old bound of 4.000 exactly the function that
/// touches every character of every page got NOT a single embedding —
/// although `sink_emit_char` with 18 instructions and one block sits far
/// below every callee bound. A big function is not automatically cold; with
/// a state machine the opposite holds.
pub(crate) const MAX_CALLER_INSTS: usize = 24000;
/// Upper bound on the instructions of a TRIVIAL LEAF (see `trivial_leaf`).
const MAX_TRIVIAL_INSTS: usize = 6;
/// Safety bound on trivial embeddings per module (code size guard).
const MAX_TRIVIAL_INLINES: usize = 200_000;
/// What the size rule lets one caller copy in (see `inline_local::Budget`).
/// Chosen against the former module-wide budget (40 bench programs: 39 execute
/// the same instructions; `bin/firnc1.fi` 5 % smaller and 1.2 % more work;
/// OrientOS kernel `.text` unchanged). A smaller second round costs `hashmap` 16 %.
const SIZE_BUDGET_FLOOR: usize = 64;
const SIZE_BUDGET_PERCENT: usize = 60;
const SIZE_BUDGET_LOOP_EXTRA: usize = 150;
/// The same for the leaves of the second round.
const HOT_LEAF_ALLOWANCE: usize = 80;
/// Largest callee embedded into a (self-)recursive caller in the middle
/// version kept for the frame budget (see `REC_SMALL`).
pub(crate) const REC_CALLER_TIER: usize = 10;

/// ROUND TK2 (Certus, r136) -- THE FRAME BUDGET OF A RECURSIVE CALLER.
///
/// A recursive caller pays every octet of frame growth once per recursion
/// level, which is why the size-ordered phase gave it nothing (round INLGZ).
/// Since the value slots are shared by lifetime (regalloc.rs,
/// `compact_frame`) an embedded body costs a recursive frame little -- but
/// "little" is a measurement, not a promise. So a recursive caller now takes
/// the same sites as every other caller (`FIRNC_INLINE_REC=1`, the default on
/// x86-64), its body as it was BEFORE the first such embedding is kept here,
/// optimised and phi-eliminated like the module (opt.rs, main.rs), and the
/// code generator compiles both and keeps the embedded one only if its frame
/// stays within `rec_frame_within_budget` (codegen_x86::emit). Otherwise the
/// function goes out as it was. `FIRNC_INLINE_REC=0` is round INLGZ (nothing
/// into recursive callers), `=1` the old one-block experiment.
static REC_ORIGINALS: std::sync::Mutex<Option<HashMap<String, Func>>> =
    std::sync::Mutex::new(None);
/// The same callers as they stood after the tiers up to `REC_CALLER_TIER` --
/// only the small bodies embedded. The code generator falls back to this
/// middle version when the full one breaks the budget (the frame of the
/// Certus `parse_primary` grew 112 -> 960 octets with everything embedded,
/// 112 -> 128 with the small bodies only).
static REC_SMALL: std::sync::Mutex<Option<HashMap<String, Func>>> =
    std::sync::Mutex::new(None);

fn table_take(t: &std::sync::Mutex<Option<HashMap<String, Func>>>) -> HashMap<String, Func> {
    t.lock().map(|mut g| g.take().unwrap_or_default()).unwrap_or_default()
}

fn table_put(t: &std::sync::Mutex<Option<HashMap<String, Func>>>, m: HashMap<String, Func>) {
    if let Ok(mut g) = t.lock() {
        match g.as_mut() {
            Some(x) => x.extend(m),
            None => *g = Some(m),
        }
    }
}

/// The kept bodies (the table is empty afterwards).
pub fn rec_originals_take() -> HashMap<String, Func> {
    table_take(&REC_ORIGINALS)
}

/// Put (back) kept bodies.
pub fn rec_originals_put(m: HashMap<String, Func>) {
    table_put(&REC_ORIGINALS, m)
}

/// The middle versions (small bodies only), taken like the kept ones.
pub fn rec_small_take() -> HashMap<String, Func> {
    table_take(&REC_SMALL)
}

/// Put (back) middle versions.
pub fn rec_small_put(m: HashMap<String, Func>) {
    table_put(&REC_SMALL, m)
}

/// The frame of the embedded body may be this much larger than the frame of
/// the kept one: 64 octets or an eighth, whichever is more.
pub fn rec_frame_within_budget(embedded: u64, kept: u64) -> bool {
    let slack = std::cmp::max(64, kept / 8);
    embedded <= kept + slack
}

fn env_usize(name: &str, dflt: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(dflt)
}

/// Name -> position of every function. The list of functions does not change
/// while bodies are embedded (only the caller's body does), so one index serves
/// a whole phase.
pub(crate) fn name_index(m: &Module) -> HashMap<String, usize> {
    m.funcs.iter().enumerate().map(|(i, f)| (f.name.clone(), i)).collect()
}

/// The HARD blocks: these are about correctness, not size. `#[inline]`
/// lifts NONE of them.
///
///  * `#[constant_time]` / `secret` -- the check in the code generator works
///    per function (SPEC 9.2). Inlined into a caller without the mark it
///    would be gone, and a timing side channel promise silently broken.
///  * `#[interrupt]` -- its own calling sequence, ends with `iretq` instead
///    of `ret` (round 52). The body does not belong into an ordinary frame.
///  * an unfinished block (`Term::Unset`) or a block list whose numbers are
///    not in order -- then `blockmap` is wrong.
pub(crate) fn allowed_at_all(callee: &Func) -> bool {
    !callee.constant_time
        && callee.secret.is_empty()
        && !callee.interrupt
        && !callee.blocks.iter().any(|b| matches!(b.term, Term::Unset))
        && callee.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i)
}

pub(crate) fn inlinable(callee: &Func) -> bool {
    // Loop free bodies WITHOUT a return value (effect through pointer
    // arguments, say the sink mutators of the tokenizer) may have more
    // blocks: their control flow is a DAG, and because `dst` is empty, not
    // even the result alloca comes about in the caller — the frame of the
    // caller stays unchanged apart from real body allocas. That is the
    // difference to value bodies: their result cell moves into the entry
    // block of the caller and changes its frame layout — which is fatal
    // for the stack scanning conservative GC (`tests/520_gc_weak.fi`,
    // round 37: `__gc_strong_raw` inlined into `create` produced phantom
    // pointers and exit 6).
    if !allowed_at_all(callee) {
        return false;
    }
    // Round EINBETTEN -- the explicit will beats the size rule.
    match callee.inline_hint {
        // `#[no_inline]`: never, no exceptions.
        Some(false) => return false,
        // `#[inline]`: the size limits do not apply. That is what the JIT
        // needs for its helpers -- their bodies are above 40 instructions,
        // and without this path the call stays.
        Some(true) => return true,
        None => {}
    }
    callee.inst_count() <= MAX_CALLEE_INSTS && callee.blocks.len() <= MAX_CALLEE_BLOCKS
}

/// Blocks of `f` that lie on a loop (inside the natural loop of some back
/// edge).
pub(crate) fn forward_only(f: &Func) -> bool {
    f.blocks.iter().all(|b| b.term.successors().iter().all(|s| *s > b.id))
}

pub(crate) fn hot_after_embed(hot: &[bool], bi: usize, new_blocks: usize) -> Vec<bool> {
    let mut v = Vec::with_capacity(hot.len() + new_blocks);
    v.extend_from_slice(&hot[..=bi]);
    v.extend(std::iter::repeat(hot[bi]).take(new_blocks));
    v.extend_from_slice(&hot[bi + 1..]);
    v
}

pub(crate) fn loop_blocks(f: &Func) -> Vec<bool> {
    let n = f.blocks.len();
    let mut on = vec![false; n];
    if !f.jumps_back() {
        return on;
    }
    let dt = crate::mem2reg::idoms(f);
    let dominates = |a: usize, b: usize| -> bool {
        let mut x = b;
        for _ in 0..=n {
            if x == a {
                return true;
            }
            let up = dt.idom[x] as usize;
            if up == x {
                return false;
            }
            x = up;
        }
        false
    };
    for (b, blk) in f.blocks.iter().enumerate() {
        if dt.rpo_num[b] == usize::MAX {
            continue;
        }
        for s in blk.term.successors() {
            let h = s as usize;
            // A dominator comes first in reverse postorder: only an edge back can close a loop.
            if h < n && dt.rpo_num[h] <= dt.rpo_num[b] && dominates(h, b) {
                for x in crate::licm::natural_loop(h, b, &dt.preds) {
                    on[x] = true;
                }
            }
        }
    }
    on
}

/// Embeds exactly one call site.
pub(crate) fn inline_one(m: &mut Module, ci: usize, bi: usize, ii: usize, gi: usize) {
    inline_one_pooled(m, ci, bi, ii, gi, None)
}

/// Stack slots the leaf inliner already made in one caller, by (size, align).
type SlotPool = HashMap<(u64, u64), Vec<Val>>;

/// `pool`: only for LEAF callees (no call inside, so two embedded bodies are
/// never alive at the same time): the k-th slot of a size/alignment class is
/// shared by all embedded bodies of the caller instead of growing the frame
/// by one slot per site. Safe because a body writes its slot before it reads
/// it (compiler-made parameter spills) and nothing in it can call out.
fn inline_one_pooled(
    m: &mut Module,
    ci: usize,
    bi: usize,
    ii: usize,
    gi: usize,
    pool: Option<&mut SlotPool>,
) {
    if gi == ci {
        let callee = m.funcs[gi].clone();
        embed_body(&mut m.funcs[ci], &callee, bi, ii, pool);
        return;
    }
    let (caller, callee) = if ci < gi {
        let (lo, hi) = m.funcs.split_at_mut(gi);
        (&mut lo[ci], &hi[0])
    } else {
        let (lo, hi) = m.funcs.split_at_mut(ci);
        (&mut hi[0], &lo[gi])
    };
    embed_body(caller, callee, bi, ii, pool);
}

/// Value ids of a callee -> ids in its caller. The ids are dense, so a list
/// does it; an embedding looks up every operand of the body.
struct ValMap(Vec<Option<Val>>);

impl ValMap {
    fn new(values: usize) -> ValMap {
        ValMap(vec![None; values])
    }

    fn insert(&mut self, from: Val, to: Val) {
        let at = from as usize;
        if at >= self.0.len() {
            self.0.resize(at + 1, None);
        }
        self.0[at] = Some(to);
    }

    fn get(&self, v: Val) -> Option<Val> {
        self.0.get(v as usize).copied().flatten()
    }
}

pub(crate) fn embed_body(caller: &mut Func, callee: &Func, bi: usize, ii: usize, pool: Option<&mut SlotPool>) {
    // Round EINBETTEN: move the body right behind the calling block.
    // Reason and measurement are at `reorder_blocks`.
    let new_ids = embed_blocks(caller, callee, bi, ii, pool);
    reorder_blocks(caller, bi, &new_ids);
}

/// Embeds the body with its blocks at the end; returns their numbers in the
/// order in which they belong behind block `bi`.
pub(crate) fn embed_blocks(
    caller: &mut Func,
    callee: &Func,
    bi: usize,
    mut ii: usize,
    mut pool: Option<&mut SlotPool>,
) -> Vec<u32> {
    let (args, dst, ret_ty, call_loc) = match &caller.blocks[bi].insts[ii] {
        // ROUND 94: the position of the CALL. Everything that belongs to the
        // call itself (the result travelling back) keeps it; everything that
        // belongs to the callee's body keeps the callee's own position.
        Inst { dst, ty, op: Op::Call { args, .. }, loc } => (args.clone(), *dst, *ty, *loc),
        _ => return Vec::new(),
    };

    // 1. Create the result slot and the body allocas in the entry block.
    //    `Func::alloca` inserts at the front — that shifts the call site
    //    when it sits in bb0 itself.
    let mut shift = 0usize;
    let result_slot = if dst.is_some() {
        shift += 1;
        Some(caller.alloca(ret_ty.bytes().max(1), ret_ty.bytes().max(1)))
    } else {
        None
    };
    let mut valmap = ValMap::new(callee.val_types.len());
    for (k, a) in args.iter().enumerate() {
        valmap.insert(k as Val, *a);
    }
    let mut used: HashMap<(u64, u64), usize> = HashMap::default();
    for b in &callee.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Alloca { size, align }) = (i.dst, &i.op) {
                if let Some(pool) = pool.as_deref_mut() {
                    let key = (*size, *align);
                    let k = used.entry(key).or_insert(0);
                    let slots = pool.entry(key).or_default();
                    if *k < slots.len() {
                        valmap.insert(d, slots[*k]);
                        *k += 1;
                        continue;
                    }
                    *k += 1;
                    let nv = caller.alloca(*size, *align);
                    slots.push(nv);
                    valmap.insert(d, nv);
                    shift += 1;
                    continue;
                }
                let nv = caller.alloca(*size, *align);
                valmap.insert(d, nv);
                shift += 1;
            }
        }
    }
    if bi == 0 {
        ii += shift;
    }

    // 2. Map the remaining values of the body onto new ids.
    let f = caller;
    for b in &callee.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                if valmap.get(d).is_some() {
                    continue;
                }
                let nv = f.val_types.len() as Val;
                f.val_types.push(callee.val_types.get(d as usize).copied().unwrap_or(FTy::Void));
                valmap.insert(d, nv);
            }
        }
    }
    let mv = |v: Val| -> Val { valmap.get(v).unwrap_or(v) };

    // 3. Create the blocks of the body + the continuation block.
    let mut blockmap: HashMap<u32, u32> = HashMap::default();
    let mut new_ids: Vec<u32> = Vec::with_capacity(callee.blocks.len() + 1);
    for b in &callee.blocks {
        let nb = f.add_block();
        blockmap.insert(b.id, nb);
        new_ids.push(nb);
    }
    let cont = f.add_block();
    new_ids.push(cont);

    // 4. Split the calling block.
    let tail: Vec<Inst> = f.blocks[bi].insts.split_off(ii + 1);
    f.blocks[bi].insts.pop(); // the `call` itself falls away
    f.blocks[bi].insts.shrink_to_fit();
    let old_term = std::mem::replace(&mut f.blocks[bi].term, Term::Br(blockmap[&callee.entry()]));
    f.blocks[cont as usize].insts = tail;
    f.blocks[cont as usize].term = old_term.clone();

    // ROUND 92 -- THE CALLING BLOCK IS NOT THE PREDECESSOR ANY MORE.
    //
    // Splitting `bi` at the call site moves its TERMINATOR into `cont`. So
    // everything `bi` used to jump to is now jumped to by `cont`, and a phi
    // in one of those blocks still names `bi` as the edge its value comes
    // in on. Re-key it.
    //
    // Found by `tests/303_wtf8_roundtrip.fi`, which printed
    // `0 0 0 0 2048 1112064` instead of `65536 2048 2049 0 1114112 0` at
    // `release-safe` and `release-fast` -- the two levels that inline -- and
    // was right at `dev` and `dev-fast`, which do not. `phi.rs` then put the
    // copy for that edge at the end of a block the control flow no longer
    // takes, so the phi's value was whatever the other edge had left behind.
    for sb in old_term.successors() {
        let sb = sb as usize;
        if sb >= f.blocks.len() {
            continue;
        }
        let np = f.blocks[sb].phi_count();
        for i in f.blocks[sb].insts[..np].iter_mut() {
            if let Op::Phi { incoming } = &mut i.op {
                for e in incoming.iter_mut() {
                    if e.0 as usize == bi {
                        e.0 = cont;
                    }
                }
                incoming.sort_by_key(|(p, _)| *p);
            }
        }
    }

    // 5. Define the result value at the start of the continuation.
    // ROUND 94: the detour load belongs to the CALL, not to the callee -- it
    // is the value arriving back at the call site.
    if let (Some(d), Some(slot)) = (dst, result_slot) {
        f.blocks[cont as usize].insts.insert(
            0,
            Inst::like(Some(d), ret_ty, Op::Load { addr: slot }, call_loc),
        );
    }

    // 6. Copy the body.
    let mut positions = crate::inline_sites::Embedding::new(&mut f.inlined, &callee.name, &callee.inlined, call_loc);
    for b in &callee.blocks {
        let nb = blockmap[&b.id] as usize;
        for i in &b.insts {
            if matches!(i.op, Op::Alloca { .. }) {
                continue; // stands at the entry block already
            }
            let op = remap_op(&i.op, &mv, Some(&blockmap));
            // ROUND 94 -- THE POINT OF THE ROUND. The copied instruction keeps
            // the position it has in the CALLEE. Without this line the
            // debugger reports the caller's line for code that stands
            // somewhere else entirely, which is exactly the lie that started
            // this round (`fir::Loc`).
            f.blocks[nb].insts.push(Inst::like(i.dst.map(&mv), i.ty, op, positions.loc(i.loc)));
        }
        f.blocks[nb].term = match &b.term {
            Term::Br(t) => Term::Br(blockmap[t]),
            Term::BrCond { cond, then_bb, else_bb } => Term::BrCond {
                cond: mv(*cond),
                then_bb: blockmap[then_bb],
                else_bb: blockmap[else_bb],
            },
            Term::Switch { val, ty, cases, default } => Term::Switch {
                val: mv(*val),
                ty: *ty,
                cases: cases.iter().map(|(k, t)| (*k, blockmap[t])).collect(),
                default: blockmap[default],
            },
            Term::Ret(v) => {
                if let (Some(v), Some(slot)) = (v, result_slot) {
                    // The `ret` of the callee: its own position, not the
                    // caller's.
                    f.blocks[nb].insts.push(Inst::like(
                        None,
                        ret_ty,
                        Op::Store { addr: slot, val: mv(*v) },
                        b.insts.last().map(|x| positions.loc(x.loc)).unwrap_or(call_loc),
                    ));
                }
                Term::Br(cont)
            }
            Term::Unset => Term::Br(cont),
        };
    }

    new_ids
}

/// ROUND 92 -- `blockmap` is the callee's block numbering translated into
/// the caller's. Only `Op::Phi` needs it: its entries name BLOCKS, and a
/// block of the callee has a different number inside the caller. Everything
/// else names values alone and passes `None`.
fn remap_op(op: &Op, mv: &dyn Fn(Val) -> Val, blockmap: Option<&HashMap<u32, u32>>) -> Op {
    match op {
        Op::Const(c) => Op::Const(*c),
        Op::Phi { incoming } => {
            let mut inc: Vec<(crate::fir::BlockId, Val)> = incoming
                .iter()
                .map(|(b, v)| (blockmap.map(|m| m[b]).unwrap_or(*b), mv(*v)))
                .collect();
            inc.sort_by_key(|(b, _)| *b);
            Op::Phi { incoming: inc }
        }
        Op::Copy { src } => Op::Copy { src: mv(*src) },
        Op::Alloca { size, align } => Op::Alloca { size: *size, align: *align },
        Op::Bin(o, a, b) => Op::Bin(*o, mv(*a), mv(*b)),
        // ROUND 72 — checked/wrap/sat arithmetic: same operand shape as
        // `Op::Bin`, the message text travels unchanged (it names no FIR
        // value, only file/line/operator text baked in at lowering time).
        Op::BinWrapSat { kind, op, a, b } => {
            Op::BinWrapSat { kind: *kind, op: *op, a: mv(*a), b: mv(*b) }
        }
        Op::CheckedBin { op, a, b, msg } => {
            Op::CheckedBin { op: *op, a: mv(*a), b: mv(*b), msg: msg.clone() }
        }
        Op::CheckedDiv { op, a, b, msg_zero, msg_range } => Op::CheckedDiv {
            op: *op,
            a: mv(*a),
            b: mv(*b),
            msg_zero: msg_zero.clone(),
            msg_range: msg_range.clone(),
        },
        Op::CheckedCast { src, from, msg } => {
            Op::CheckedCast { src: mv(*src), from: *from, msg: msg.clone() }
        }
        Op::CheckedIdx { idx, len, msg } => {
            Op::CheckedIdx { idx: mv(*idx), len: *len, msg: msg.clone() }
        }
        Op::CheckedIdxV { idx, len, msg } => {
            Op::CheckedIdxV { idx: mv(*idx), len: mv(*len), msg: msg.clone() }
        }
        Op::Cmp { op, ty, a, b } => Op::Cmp { op: *op, ty: *ty, a: mv(*a), b: mv(*b) },
        Op::Un(o, a) => Op::Un(*o, mv(*a)),
        Op::Cast { src, from } => Op::Cast { src: mv(*src), from: *from },
        Op::Load { addr } => Op::Load { addr: mv(*addr) },
        Op::Store { addr, val } => Op::Store { addr: mv(*addr), val: mv(*val) },
        Op::PtrAdd { base, off } => Op::PtrAdd { base: mv(*base), off: mv(*off) },
        Op::Call { name, args } => {
            Op::Call { name: name.clone(), args: args.iter().map(|a| mv(*a)).collect() }
        }
        Op::CallIndirect { target, args } => Op::CallIndirect {
            target: mv(*target),
            args: args.iter().map(|a| mv(*a)).collect(),
        },
        Op::Simd { kind, args, imm } => Op::Simd {
            kind: *kind,
            args: args.iter().map(|a| mv(*a)).collect(),
            imm: *imm,
        },
        Op::VtabAddr { table } => Op::VtabAddr { table: table.clone() },
        Op::FnRef { name } => Op::FnRef { name: name.clone() },
        Op::GlobalAddr { name } => Op::GlobalAddr { name: name.clone() },
        Op::Syscall { args } => Op::Syscall { args: args.iter().map(|a| mv(*a)).collect() },
        Op::CopyMem { dst, src, size } => {
            Op::CopyMem { dst: mv(*dst), src: mv(*src), size: *size }
        }
        Op::Select { cond, a, b } => Op::Select { cond: mv(*cond), a: mv(*a), b: mv(*b) },
        Op::Barrier { val } => Op::Barrier { val: mv(*val) },
        Op::SecureZero { addr, size } => Op::SecureZero { addr: mv(*addr), size: mv(*size) },
        Op::MemCopy { dst, src, n, esz } => {
            Op::MemCopy { dst: mv(*dst), src: mv(*src), n: mv(*n), esz: *esz }
        }
        Op::AtomicAdd { addr, val } => Op::AtomicAdd { addr: mv(*addr), val: mv(*val) },
        Op::AtomicCas { addr, erw, new } => {
            Op::AtomicCas { addr: mv(*addr), erw: mv(*erw), new: mv(*new) }
        }
        Op::ThreadSpawn { arg, stack, ctid } => {
            Op::ThreadSpawn { arg: mv(*arg), stack: mv(*stack), ctid: mv(*ctid) }
        }
        Op::ThreadSelf => Op::ThreadSelf,
        Op::GcAddr { regs } => Op::GcAddr { regs: *regs },
        Op::Asm { template, out, in_regs, ins, out_regs, outs, clobber } => Op::Asm {
            template: template.clone(),
            out: out.clone(),
            in_regs: in_regs.clone(),
            ins: ins.iter().map(|a| mv(*a)).collect(),
            out_regs: out_regs.clone(),
            outs: outs.iter().map(|a| mv(*a)).collect(),
            clobber: clobber.clone(),
        },
        Op::MmioLoad { addr } => Op::MmioLoad { addr: mv(*addr) },
        Op::MmioStore { addr, val } => Op::MmioStore { addr: mv(*addr), val: mv(*val) },
    }
}

/// Round EINBETTEN -- only the EXPLICITLY requested inlinings.
///
/// This is the pass for the default level (`dev-fast`). The size rule stays
/// off there: it makes the call stack unreadable, and `dev-fast` is the
/// level people debug at. `#[inline]` on the other hand is a promise to the
/// programmer -- it must not depend on the build switch, otherwise one
/// silently measures something other than what one built (as round JIT
/// did).
pub fn inline_module_requested_only(m: &mut Module) -> usize {
    crate::inline_local::run(m, Policy::Requested).0
}

/// Round EINBETTEN -- MOVE THE BLOCKS OF THE INLINED BODY FORWARD.
///
/// `Func::add_block` only appends. An inlined body therefore lands at the
/// END of the function, even if the call site sits in the first loop. That
/// is not cosmetic:
///
/// `regalloc.rs` builds live intervals as `[smallest position, largest
/// position]` over the LINEAR block order (`live.block_start` /
/// `live.block_end`). If the body sits behind all other blocks, the
/// interval of every value that lives into the body and back out spans the
/// WHOLE function -- including unrelated loops. There it collides with
/// their values and gets spilled.
///
/// MEASURED (dev-fast, round EINBETTEN):
///   * one loop, the body lands right next to it:
///     2.35 ns -> 1.08 ns per iteration = 2.2x BETTER.
///   * the same computation, but TWO loops in `main`, the body lands behind
///     the second: 2.37 ns -> 3.44 ns = WORSE.
/// Same body, same inlining -- only the block distance decides.
///
/// So the blocks are reordered here: the body and the continuation block
/// move right behind the calling block. Block numbers are an INDEX
/// (everywhere in the compiler `b.id as usize == i`, see `mem2reg.rs`,
/// `opt.rs`, `regalloc.rs`), so number, jump targets and the block operands
/// of every `phi` have to be rewritten together.
pub(crate) fn reorder_blocks(f: &mut Func, after: usize, new_ids: &[u32]) {
    let n = f.blocks.len();
    if new_ids.is_empty() || after >= n {
        return;
    }
    let k = new_ids.len();
    if k < n && after < n - k && new_ids.iter().enumerate().all(|(i, &id)| id as usize == n - k + i) {
        reorder_tail_blocks(f, after, k);
        return;
    }
    // The desired order: everything up to and including `after`, then the
    // new blocks, then the rest.
    let new_set: crate::fx::HashSet<u32> = new_ids.iter().copied().collect();
    let mut order: Vec<u32> = Vec::with_capacity(n);
    for i in 0..=after {
        let id = i as u32;
        if !new_set.contains(&id) {
            order.push(id);
        }
    }
    for &b in new_ids {
        order.push(b);
    }
    for i in (after + 1)..n {
        let id = i as u32;
        if !new_set.contains(&id) {
            order.push(id);
        }
    }
    if order.len() != n {
        return; // something is off -- better not reorder at all
    }
    apply_block_order(f, &order);
}

fn reorder_tail_blocks(f: &mut Func, after: usize, k: usize) {
    let n = f.blocks.len();
    let base = n - k;
    f.blocks[after + 1..].rotate_right(k);
    let mv = |x: u32| -> u32 {
        let x = x as usize;
        (if x <= after {
            x
        } else if x >= base {
            after + 1 + (x - base)
        } else {
            x + k
        }) as u32
    };
    for (i, b) in f.blocks.iter_mut().enumerate() {
        b.id = i as u32;
        match &mut b.term {
            Term::Br(t) => *t = mv(*t),
            Term::BrCond { then_bb, else_bb, .. } => {
                *then_bb = mv(*then_bb);
                *else_bb = mv(*else_bb);
            }
            Term::Switch { cases, default, .. } => {
                for c in cases.iter_mut() {
                    c.1 = mv(c.1);
                }
                *default = mv(*default);
            }
            Term::Ret(_) | Term::Unset => {}
        }
        let np = b.phi_count();
        for inst in b.insts[..np].iter_mut() {
            if let Op::Phi { incoming } = &mut inst.op {
                for e in incoming.iter_mut() {
                    e.0 = mv(e.0);
                }
                incoming.sort_by_key(|(p, _)| *p);
            }
        }
    }
}

/// Brings the blocks into the order `order` (old numbers, every block exactly once)
/// and rewrites jump targets and phi edges.
pub(crate) fn apply_block_order(f: &mut Func, order: &[u32]) {
    let n = f.blocks.len();
    if order.len() != n {
        return;
    }
    // old -> new
    let mut map = vec![0u32; n];
    for (new_i, &old) in order.iter().enumerate() {
        map[old as usize] = new_i as u32;
    }
    // Bring the blocks into the new order ...
    let old_blocks = std::mem::take(&mut f.blocks);
    let mut by_id: Vec<Option<crate::fir::Block>> = old_blocks.into_iter().map(Some).collect();
    let mut new_blocks: Vec<crate::fir::Block> = Vec::with_capacity(n);
    for &old in order {
        let mut b = by_id[old as usize].take().expect("block handed out twice");
        b.id = map[old as usize];
        new_blocks.push(b);
    }
    f.blocks = new_blocks;
    // ... and carry every block operand along: jump targets and phi edges.
    let mv = |b: &u32| -> u32 { map[*b as usize] };
    for b in f.blocks.iter_mut() {
        b.term = match &b.term {
            Term::Br(t) => Term::Br(mv(t)),
            Term::BrCond { cond, then_bb, else_bb } => {
                Term::BrCond { cond: *cond, then_bb: mv(then_bb), else_bb: mv(else_bb) }
            }
            Term::Switch { val, ty, cases, default } => Term::Switch {
                val: *val,
                ty: *ty,
                cases: cases.iter().map(|(k, t)| (*k, mv(t))).collect(),
                default: mv(default),
            },
            Term::Ret(v) => Term::Ret(*v),
            Term::Unset => Term::Unset,
        };
        let np = b.phi_count();
        for i in b.insts[..np].iter_mut() {
            if let Op::Phi { incoming } = &mut i.op {
                for e in incoming.iter_mut() {
                    e.0 = map[e.0 as usize];
                }
                incoming.sort_by_key(|(p, _)| *p);
            }
        }
    }
}

/// A trivial leaf: one block, no calls, at most MAX_TRIVIAL_INSTS
/// instructions, no allocas. Accessors such as `__gc_ld64` (one load) and
/// `__gc_st64` (one store). A leaf cannot reach any caller, so no recursion
/// check is needed, and the body is never bigger than the call sequence it
/// replaces -- so these sites do not count against MAX_INLINES.
///
/// WHY (Certus, round FLOAT): a program that is ONE big module -- the browser
/// -- has far more than MAX_INLINES = 2000 candidate sites, and the budget
/// goes first come first served in module order. The 2000 were gone long
/// before the collector runtime (`lib/gc/gc.fi`: 316 calls of `__gc_ld64`, a
/// function whose body is one load) got a single one. Measured with
/// FIRNC_INLINE_DEBUG: 2000 embeddings, 2 of them `__gc_ld64`; callgrind on a
/// JS bench: 166 calls of `__gc_ld64` and 71 of `__gc_st64` PER ITERATION.
/// With this phase 6842 trivial sites were embedded in the interpreter
/// driver alone, and the allocation bench went from 11 547 to 6 010
/// instructions per iteration.
fn trivial_leaf(f: &Func) -> bool {
    inlinable(f)
        && f.blocks.len() == 1
        && f.inst_count() <= MAX_TRIVIAL_INSTS
        && !f.blocks.iter().any(|b| {
            b.insts
                .iter()
                .any(|i| matches!(i.op, Op::Call { .. } | Op::CallIndirect { .. } | Op::Alloca { .. }))
        })
}

/// **r591** -- the leaf inliner of `dev-fast`.
///
/// `dev-fast` has no size-rule inliner (it makes the call stack unreadable),
/// so every tiny helper (`str.chars`, `vec_elem_ptr`, `str.length`, the
/// `rt.ld*`/`st*` accessors) cost a full call: ~17 instructions for `chars`
/// of which two are the body. Measured on OpenPlan `derive`: 18 M calls of
/// `str.chars` alone = 0.4 G instructions.
///
/// What stays readable: a DEV LEAF calls nothing, is loop free, has at most
/// parameter-spill allocas (shared by all embedded bodies of one caller) and
/// contains no syscall, atomic, barrier, asm, MMIO or thread op. `Checked*`
/// ops are allowed: every copied instruction keeps the position of the callee
/// (`inline_one`), so message, position and exit code of a panic stay; only
/// the frame of the leaf is missing in the backtrace.
const MAX_DEV_LEAF_INSTS: usize = 18;
const MAX_DEV_LEAF_BLOCKS: usize = 4;
const MAX_ACCESSOR_INSTS: usize = 6;

/// A leaf that only reads or writes memory in fewer instructions than its call takes. It is embedded
/// outside of loops as well, because it would keep the helper around it from being a leaf itself.
/// Without a memory access it is a function with logic of its own, and stays one to step into.
fn accessor(f: &Func) -> bool {
    f.blocks.len() == 1
        && f.inst_count() <= MAX_ACCESSOR_INSTS
        && f.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Load { .. } | Op::Store { .. }))
}

fn dev_leaf(f: &Func) -> bool {
    if !allowed_at_all(f)
        || f.inline_hint == Some(false)
        || f.blocks.len() > MAX_DEV_LEAF_BLOCKS
        || f.inst_count() > MAX_DEV_LEAF_INSTS
        || !f.no_coalesce.is_empty()
    {
        return false;
    }
    for b in &f.blocks {
        // loop free: every edge goes forward (blocks are numbered by position)
        if b.term.successors().iter().any(|s| *s <= b.id) {
            return false;
        }
        if b.insts.iter().any(|i| !matches!(
            i.op,
            Op::Const(_)
                | Op::Bin(..)
                | Op::BinWrapSat { .. }
                | Op::Cmp { .. }
                | Op::Un(..)
                | Op::Cast { .. }
                | Op::Load { .. }
                | Op::Store { .. }
                | Op::PtrAdd { .. }
                | Op::Select { .. }
                | Op::Alloca { .. }
                | Op::Phi { .. }
                | Op::CheckedBin { .. }
                | Op::CheckedDiv { .. }
                | Op::CheckedCast { .. }
                | Op::CheckedIdx { .. }
        )) {
            return false;
        }
    }
    true
}

/// r591 -- one round of the dev-fast leaf inliner. Returns the number of
/// embeddings and the callers that received one.
pub fn inline_module_dev_leaves(m: &mut Module) -> (usize, Vec<usize>) {
    let dbg = std::env::var("FIRNC_INLINE_DEBUG").is_ok();
    let leaf: Vec<bool> = m.funcs.iter().map(dev_leaf).collect();
    let mut changed = Vec::new();
    let accessors: Vec<bool> = m.funcs.iter().map(accessor).collect();
    let n = inline_flagged_leaves_x(m, &leaf, dbg, Some(&accessors), &mut changed);
    changed.sort();
    changed.dedup();
    (n, changed)
}

/// Phase 1 of the first round: embed every call of a trivial leaf, outside
/// the budget. Returns the number of embeddings; the callers that received
/// one are appended to `changed`.
fn inline_trivial_leaves(m: &mut Module, dbg: bool, changed: &mut Vec<usize>) -> usize {
    let triv: Vec<bool> = crate::parfn::map_slice(&m.funcs, trivial_leaf);
    inline_flagged_leaves(m, &triv, dbg, changed)
}

/// Embeds every call of a function flagged in `triv` (outside the budget; the
/// callee must be a leaf, so it cannot reach its caller).
fn inline_flagged_leaves(m: &mut Module, triv: &[bool], dbg: bool, changed: &mut Vec<usize>) -> usize {
    inline_flagged_leaves_x(m, triv, dbg, None, changed)
}

/// `anywhere`: only call sites inside a loop of the caller (the sites that run often) and calls of
/// the functions flagged here; a caller without such a site is not touched and not re-optimized --
/// that is what keeps the compile time of `dev-fast` down. `None` takes every site.
fn inline_flagged_leaves_x(
    m: &mut Module,
    triv: &[bool],
    dbg: bool,
    anywhere: Option<&[bool]>,
    changed: &mut Vec<usize>,
) -> usize {
    if !triv.iter().any(|t| *t) {
        return 0;
    }
    let idx: HashMap<String, usize> =
        m.funcs.iter().enumerate().map(|(i, f)| (f.name.clone(), i)).collect();
    if anywhere.is_none() && !dbg && crate::parfn::threads() > 1 {
        if let Some(n) = inline_flagged_leaves_par(m, triv, &idx, changed) {
            return n;
        }
    }
    let mut n = 0usize;
    for ci in 0..m.funcs.len() {
        {
            let c = &m.funcs[ci];
            if c.constant_time || !c.secret.is_empty() {
                continue;
            }
        }
        let mut pool: SlotPool = HashMap::default();
        // Resume the scan where the last embedding happened: the blocks
        // before it hold no trivial call any more.
        let mut start_b = 0usize;
        loop {
            if n >= MAX_TRIVIAL_INLINES {
                return n;
            }
            let caller = &m.funcs[ci];
            if caller.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
                break;
            }
            let hot = std::cell::OnceCell::new();
            let wanted = |bi: usize, gi: usize| {
                anywhere.map_or(true, |a| a[gi] || hot.get_or_init(|| loop_blocks(caller))[bi])
            };
            let mut site: Option<(usize, usize, usize)> = None;
            'scan: for bi in start_b..caller.blocks.len() {
                for (ii, inst) in caller.blocks[bi].insts.iter().enumerate() {
                    if let Op::Call { name, args } = &inst.op {
                        if let Some(&gi) = idx.get(name) {
                            if gi != ci
                                && triv[gi]
                                && wanted(bi, gi)
                                && m.funcs[gi].params.len() == args.len()
                                && !(inst.dst.is_some() && m.funcs[gi].ret == FTy::Void)
                            {
                                site = Some((bi, ii, gi));
                                break 'scan;
                            }
                        }
                    }
                }
            }
            match site {
                Some((bi, ii, gi)) => {
                    if dbg {
                        eprintln!("inline-trivial: {} <- {}", m.funcs[ci].name, m.funcs[gi].name);
                    }
                    inline_one_pooled(m, ci, bi, ii, gi, Some(&mut pool));
                    changed.push(ci);
                    n += 1;
                    start_b = bi;
                }
                None => break,
            }
        }
    }
    n
}

fn flagged_leaf_site(
    f: &Func,
    start_b: usize,
    idx: &HashMap<String, usize>,
    bodies: &[Option<Func>],
) -> Option<(usize, usize, usize)> {
    for bi in start_b..f.blocks.len() {
        for (ii, inst) in f.blocks[bi].insts.iter().enumerate() {
            if let Op::Call { name, args } = &inst.op {
                if let Some(&gi) = idx.get(name) {
                    if let Some(body) = &bodies[gi] {
                        if body.params.len() == args.len() && !(inst.dst.is_some() && body.ret == FTy::Void) {
                            return Some((bi, ii, gi));
                        }
                    }
                }
            }
        }
    }
    None
}

fn embed_flagged_leaves(f: &mut Func, idx: &HashMap<String, usize>, bodies: &[Option<Func>]) -> usize {
    if f.constant_time || !f.secret.is_empty() {
        return 0;
    }
    let mut pool: SlotPool = HashMap::default();
    let mut start_b = 0usize;
    let mut n = 0usize;
    loop {
        if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
            break;
        }
        match flagged_leaf_site(f, start_b, idx, bodies) {
            Some((bi, ii, gi)) => {
                let body = bodies[gi].as_ref().expect("flagged leaf body");
                embed_body(f, body, bi, ii, Some(&mut pool));
                n += 1;
                start_b = bi;
            }
            None => break,
        }
    }
    n
}

fn count_flagged_leaf_sites(f: &Func, idx: &HashMap<String, usize>, bodies: &[Option<Func>]) -> usize {
    if f.constant_time || !f.secret.is_empty() || f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return 0;
    }
    let mut n = 0usize;
    for b in &f.blocks {
        for inst in &b.insts {
            if let Op::Call { name, args } = &inst.op {
                if let Some(&gi) = idx.get(name) {
                    if let Some(body) = &bodies[gi] {
                        if body.params.len() == args.len() && !(inst.dst.is_some() && body.ret == FTy::Void) {
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    n
}

fn inline_flagged_leaves_par(
    m: &mut Module,
    triv: &[bool],
    idx: &HashMap<String, usize>,
    changed: &mut Vec<usize>,
) -> Option<usize> {
    let bodies: Vec<Option<Func>> = m
        .funcs
        .iter()
        .zip(triv)
        .map(|(f, t)| if *t { Some(f.clone()) } else { None })
        .collect();
    let counts: Vec<usize> = crate::parfn::map_slice(&m.funcs, |f| count_flagged_leaf_sites(f, idx, &bodies));
    let total: usize = counts.iter().sum();
    if total >= MAX_TRIVIAL_INLINES {
        return None;
    }
    let tasks: Vec<(&mut Func, usize)> = m
        .funcs
        .iter_mut()
        .zip(&counts)
        .filter(|(_, c)| **c > 0)
        .map(|(f, _)| (f, 1usize))
        .collect();
    let stats = crate::parfn::run(tasks, |f, s| {
        s.inlined += embed_flagged_leaves(f, idx, &bodies);
    });
    for (ci, c) in counts.iter().enumerate() {
        for _ in 0..*c {
            changed.push(ci);
        }
    }
    Some(stats.inlined)
}

/// Embeds as long as the heuristic allows. Yields the number of embedded
/// calls.
#[cfg(test)]
fn inline_module(m: &mut Module) -> usize {
    inline_module_tracked(m).0
}

/// The first round: every trivial leaf, then what the size rule gives each
/// caller. Returns the embeddings and the callers that received one.
pub fn inline_module_tracked(m: &mut Module) -> (usize, Vec<usize>) {
    let mut changed = Vec::new();
    let mut n = 0usize;
    if std::env::var_os("FIRNC_NO_TRIVIAL").is_none() {
        n += inline_trivial_leaves(m, std::env::var_os("FIRNC_INLINE_DEBUG").is_some(), &mut changed);
    }
    let budget = Budget {
        floor: env_usize("FIRNC_INLINE_FLOOR", SIZE_BUDGET_FLOOR),
        percent: env_usize("FIRNC_INLINE_PCT", SIZE_BUDGET_PERCENT),
        loop_extra: env_usize("FIRNC_INLINE_LOOP", SIZE_BUDGET_LOOP_EXTRA),
    };
    // The frame budget is decided in codegen_x86 and only the x86-64 frames
    // share slots by lifetime: elsewhere a recursive caller takes nothing.
    let rec_default = usize::from(crate::target::x86_64_machine());
    let recursive_callers = env_usize("FIRNC_INLINE_REC", rec_default) != 0;
    let (embedded, callers) = crate::inline_local::run(m, Policy::Size { budget, recursive_callers });
    n += embedded;
    changed.extend(callers);
    changed.sort_unstable();
    changed.dedup();
    (n, changed)
}

/// TEMPO 15 -- the SECOND round, after every function has been optimized
/// again: leaves at call sites inside loops. A body that was above the size
/// bound before the clean-up (`mp3__scale_pcm4` after three copies of
/// `bcast`) is small now. Returns the number of embeddings and the callers
/// that received one (only those need optimizing again).
pub fn inline_module_again(m: &mut Module) -> (usize, Vec<usize>) {
    let allowance = env_usize("FIRNC_INLINE_HOT", HOT_LEAF_ALLOWANCE);
    crate::inline_local::run(m, Policy::HotLeaves { allowance })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fir::{BinOp, CmpOp, Term};

    fn add_fn() -> Func {
        let mut g = Func::new("add", vec![FTy::I32, FTy::I32], FTy::I32);
        let s = g.push(0, FTy::I32, Op::Bin(BinOp::Add, 0, 1));
        g.set_term(0, Term::Ret(Some(s)));
        g
    }

    fn main_calling(callee: &str) -> Func {
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let b = f.push(0, FTy::I32, Op::Const(40));
        let r = f.push(0, FTy::I32, Op::Call { name: callee.into(), args: vec![a, b] });
        f.set_term(0, Term::Ret(Some(r)));
        f
    }

    /// Like `main_calling`, but the call sits in a loop (block 1 loops on
    /// itself): the dev-fast leaf inliner only touches such call sites.
    fn main_calling_in_loop(callee: &str) -> Func {
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let b = f.push(0, FTy::I32, Op::Const(40));
        let l = f.add_block();
        let x = f.add_block();
        f.set_term(0, Term::Br(l));
        let r = f.push(l, FTy::I32, Op::Call { name: callee.into(), args: vec![a, b] });
        f.set_term(l, Term::BrCond { cond: r, then_bb: l, else_bb: x });
        f.set_term(x, Term::Ret(Some(r)));
        f
    }

    fn calls_in(m: &Module, func: &str) -> usize {
        let f = m.funcs.iter().find(|f| f.name == func).expect("function");
        f.blocks.iter().flat_map(|b| b.insts.iter()).filter(|i| matches!(i.op, Op::Call { .. })).count()
    }

    /// r591: the dev-fast leaf inliner embeds a call-free, loop-free body
    /// when the call site is inside a loop of the caller, and leaves a call
    /// outside every loop alone.
    #[test]
    fn dev_leaf_is_embedded() {
        let mut m = Module::new();
        m.funcs.push(add_fn());
        m.funcs.push(main_calling_in_loop("add"));
        let (n, changed) = inline_module_dev_leaves(&mut m);
        assert_eq!(n, 1);
        assert_eq!(changed.len(), 1);
        assert_eq!(calls_in(&m, "main"), 0);

        let mut m = Module::new();
        m.funcs.push(add_fn());
        m.funcs.push(main_calling("add"));
        assert_eq!(inline_module_dev_leaves(&mut m), (0, vec![]), "logic outside a loop stays a call");
        assert_eq!(calls_in(&m, "main"), 1);
    }

    /// r591: a callee that calls anything is no dev leaf (its frame would
    /// vanish from a call stack), nor is one that carries `#[no_inline]`.
    #[test]
    fn an_accessor_is_embedded_anywhere() {
        let mut reader = add_fn();
        let load = Inst::new(Some(reader.new_val_pub(FTy::I64)), FTy::I64, Op::Load { addr: 0 });
        reader.blocks[0].insts.insert(0, load);
        let mut m = Module::new();
        m.funcs.push(reader);
        m.funcs.push(main_calling("add"));
        assert_eq!(inline_module_dev_leaves(&mut m), (1, vec![1]));
        assert_eq!(calls_in(&m, "main"), 0);
    }

    #[test]
    fn dev_leaf_refuses_callers_and_no_inline() {
        let mut m = Module::new();
        let mut g = Func::new("g", vec![FTy::I32, FTy::I32], FTy::I32);
        let r = g.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![0, 1] });
        g.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(add_fn());
        m.funcs.push(g);
        m.funcs.push(main_calling("g"));
        assert!(!dev_leaf(&m.funcs[1]));
        let mut h = add_fn();
        h.inline_hint = Some(false);
        assert!(!dev_leaf(&h));
        assert!(dev_leaf(&m.funcs[0]));
    }

    #[test]
    fn less_call_becomes_embedded_and_folded() {
        let mut m = Module::new();
        m.funcs.push(add_fn());
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let b = f.push(0, FTy::I32, Op::Const(40));
        let r = f.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![a, b] });
        f.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 1);
        let main = m.funcs.iter().find(|f| f.name == "main").expect("main");
        assert!(!main
            .blocks
            .iter()
            .any(|b| b.insts.iter().any(|i| matches!(i.op, Op::Call { .. }))));
        crate::opt::optimize(&mut m);
        let main = m.funcs.iter().find(|f| f.name == "main").expect("main");
        // 2 + 40 becomes a single constant after embedding
        assert_eq!(main.inst_count(), 1);
        assert!(main.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Const(42))));
    }

    #[test]
    fn recursion_becomes_not_embedded() {
        let mut m = Module::new();
        let mut f = Func::new("fact", vec![FTy::I32], FTy::I32);
        let one = f.push(0, FTy::I32, Op::Const(1));
        let c = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Le, ty: FTy::I32, a: 0, b: one });
        let bt = f.add_block();
        let be = f.add_block();
        f.set_term(0, Term::BrCond { cond: c, then_bb: bt, else_bb: be });
        f.set_term(bt, Term::Ret(Some(one)));
        let sub = f.push(be, FTy::I32, Op::Bin(BinOp::Sub, 0, one));
        let rc = f.push(be, FTy::I32, Op::Call { name: "fact".into(), args: vec![sub] });
        let mu = f.push(be, FTy::I32, Op::Bin(BinOp::Mul, 0, rc));
        f.set_term(be, Term::Ret(Some(mu)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 0);
    }

    #[test]
    fn several_rets_stay_correct() {
        // fn max(a,b) { if a<b { return b } return a }
        let mut g = Func::new("max", vec![FTy::I32, FTy::I32], FTy::I32);
        let c = g.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::I32, a: 0, b: 1 });
        let bt = g.add_block();
        let be = g.add_block();
        g.set_term(0, Term::BrCond { cond: c, then_bb: bt, else_bb: be });
        g.set_term(bt, Term::Ret(Some(1)));
        g.set_term(be, Term::Ret(Some(0)));
        let mut m = Module::new();
        m.funcs.push(g);
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(3));
        let b = f.push(0, FTy::I32, Op::Const(9));
        let r = f.push(0, FTy::I32, Op::Call { name: "max".into(), args: vec![a, b] });
        f.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 1);
        crate::opt::optimize(&mut m);
        let main = m.funcs.iter().find(|f| f.name == "main").expect("main");
        assert!(main.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Const(9))));
    }

    /// Round EINBETTEN: `#[no_inline]` forbids inlining, even if the body is
    /// tiny and the size rule would have taken it.
    #[test]
    fn no_inline_forbids_inlining() {
        let mut m = Module::new();
        let mut g = add_fn();
        g.inline_hint = Some(false);
        m.funcs.push(g);
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let r = f.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![a, a] });
        f.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 0);
    }

    /// `#[inline]` lifts the SIZE LIMIT: a body above `MAX_CALLEE_INSTS` is
    /// inlined, which the rule would otherwise refuse.
    #[test]
    fn inline_lifts_the_size_limit() {
        // A body with clearly more than MAX_CALLEE_INSTS instructions.
        let mut g = Func::new("big", vec![FTy::I32], FTy::I32);
        let mut cur: Val = 0;
        for _ in 0..(MAX_CALLEE_INSTS + 10) {
            cur = g.push(0, FTy::I32, Op::Bin(BinOp::Add, cur, 0));
        }
        g.set_term(0, Term::Ret(Some(cur)));
        assert!(g.inst_count() > MAX_CALLEE_INSTS);
        let build = |g: Func| {
            let mut m = Module::new();
            m.funcs.push(g);
            let mut f = Func::new("main", vec![], FTy::I32);
            let a = f.push(0, FTy::I32, Op::Const(1));
            let r = f.push(0, FTy::I32, Op::Call { name: "big".into(), args: vec![a] });
            f.set_term(0, Term::Ret(Some(r)));
            m.funcs.push(f);
            m
        };
        // without the mark: the size rule refuses
        let mut m1 = build(g.clone());
        assert_eq!(inline_module(&mut m1), 0);
        // with #[inline]: inlined
        g.inline_hint = Some(true);
        let mut m2 = build(g);
        assert_eq!(inline_module(&mut m2), 1);
    }

    /// The HARD blocks stay: `#[inline]` on a `#[constant_time]` function
    /// changes nothing. That is a question of correctness (SPEC 9.2).
    #[test]
    fn inline_does_not_lift_the_hard_blocks() {
        let mut m = Module::new();
        let mut g = add_fn();
        g.constant_time = true;
        g.inline_hint = Some(true);
        m.funcs.push(g);
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let r = f.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![a, a] });
        f.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 0);
    }

    /// Recursion stays blocked too, with `#[inline]` as without.
    #[test]
    fn inline_does_not_break_the_recursion_block() {
        let mut m = Module::new();
        let mut f = Func::new("fact", vec![FTy::I32], FTy::I32);
        f.inline_hint = Some(true);
        let one = f.push(0, FTy::I32, Op::Const(1));
        let c = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Le, ty: FTy::I32, a: 0, b: one });
        let bt = f.add_block();
        let be = f.add_block();
        f.set_term(0, Term::BrCond { cond: c, then_bb: bt, else_bb: be });
        f.set_term(bt, Term::Ret(Some(one)));
        let sub = f.push(be, FTy::I32, Op::Bin(BinOp::Sub, 0, one));
        let rc = f.push(be, FTy::I32, Op::Call { name: "fact".into(), args: vec![sub] });
        let mu = f.push(be, FTy::I32, Op::Bin(BinOp::Mul, 0, rc));
        f.set_term(be, Term::Ret(Some(mu)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 0);
    }

    /// The pass of the default level takes ONLY what carries `#[inline]`.
    #[test]
    fn requested_only_takes_only_marked() {
        let build = |hint: Option<bool>| {
            let mut m = Module::new();
            let mut g = add_fn();
            g.inline_hint = hint;
            m.funcs.push(g);
            let mut f = Func::new("main", vec![], FTy::I32);
            let a = f.push(0, FTy::I32, Op::Const(2));
            let r = f.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![a, a] });
            f.set_term(0, Term::Ret(Some(r)));
            m.funcs.push(f);
            m
        };
        // without the mark: the default pass leaves the call alone ...
        let mut m1 = build(None);
        assert_eq!(inline_module_requested_only(&mut m1), 0);
        // ... although the size rule would have taken it.
        let mut m2 = build(None);
        assert_eq!(inline_module(&mut m2), 1);
        // with the mark: the default pass takes it too.
        let mut m3 = build(Some(true));
        assert_eq!(inline_module_requested_only(&mut m3), 1);
    }

    #[test]
    fn constant_time_funcs_stay_separate() {
        let mut m = Module::new();
        let mut g = add_fn();
        g.constant_time = true;
        m.funcs.push(g);
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::I32, Op::Const(2));
        let r = f.push(0, FTy::I32, Op::Call { name: "add".into(), args: vec![a, a] });
        f.set_term(0, Term::Ret(Some(r)));
        m.funcs.push(f);
        assert_eq!(inline_module(&mut m), 0);
    }

    /// A straight-line function of `n` instructions (`n` adds of the
    /// parameter), one block, no calls: a leaf of a size we choose.
    pub(crate) fn chain_fn(name: &str, n: usize) -> Func {
        let mut g = Func::new(name, vec![FTy::I32], FTy::I32);
        let mut v: Val = 0;
        for _ in 0..n {
            v = g.push(0, FTy::I32, Op::Bin(BinOp::Add, v, 0));
        }
        g.set_term(0, Term::Ret(Some(v)));
        g
    }

    /// A caller that calls each of `callees` once per entry, in order.
    pub(crate) fn caller_of(name: &str, callees: &[&str]) -> Func {
        let mut f = Func::new(name, vec![], FTy::I32);
        let mut acc = f.push(0, FTy::I32, Op::Const(1));
        for c in callees {
            acc = f.push(0, FTy::I32, Op::Call { name: (*c).into(), args: vec![acc] });
        }
        f.set_term(0, Term::Ret(Some(acc)));
        f
    }

    pub(crate) fn calls_to_func(f: &Func, callee: &str) -> usize {
        f.blocks
            .iter()
            .map(|b| b.insts.iter().filter(|i| matches!(&i.op, Op::Call { name, .. } if name == callee)).count())
            .sum()
    }

    pub(crate) fn calls_to(m: &Module, caller: &str, callee: &str) -> usize {
        calls_to_func(m.funcs.iter().find(|f| f.name == caller).expect("caller"), callee)
    }

    #[test]
    fn trivial_leaves_do_not_count_against_the_budget() {
        // 2500 call sites of a one instruction leaf: more than MAX_INLINES
        // (2000), and every one of them must be embedded (Certus: the GC
        // runtime's `__gc_ld64` accessors).
        let mut m = Module::new();
        m.funcs.push(chain_fn("leaf", 1));
        let names: Vec<&str> = std::iter::repeat("leaf").take(2500).collect();
        m.funcs.push(caller_of("user", &names));
        let n = inline_module(&mut m);
        assert_eq!(n, 2500);
        assert_eq!(calls_to(&m, "user", "leaf"), 0);
    }

    #[test]
    fn requested_sites_do_not_count_against_the_module_budget() {
        let build = |hint: Option<bool>| {
            let mut m = Module::new();
            let mut g = chain_fn("leaf", 12);
            g.inline_hint = hint;
            m.funcs.push(g);
            let names: Vec<&str> = std::iter::repeat("leaf").take(2500).collect();
            m.funcs.push(caller_of("user", &names));
            m
        };
        let mut marked = build(Some(true));
        assert_eq!(inline_module_requested_only(&mut marked), 2500);
        assert_eq!(calls_to(&marked, "user", "leaf"), 0);
        let mut plain = build(None);
        assert_eq!(inline_module_requested_only(&mut plain), 0);
    }

    #[test]
    fn a_leaf_above_the_trivial_bound_is_not_a_trivial_leaf() {
        assert!(trivial_leaf(&chain_fn("a", MAX_TRIVIAL_INSTS)));
        assert!(!trivial_leaf(&chain_fn("b", MAX_TRIVIAL_INSTS + 1)));
        // calls and allocas disqualify
        let mut g = Func::new("c", vec![], FTy::I32);
        let r = g.push(0, FTy::I32, Op::Call { name: "x".into(), args: vec![] });
        g.set_term(0, Term::Ret(Some(r)));
        assert!(!trivial_leaf(&g));
    }

    #[test]
    fn the_frame_budget_is_sixty_four_octets_or_an_eighth() {
        assert!(rec_frame_within_budget(112, 112));
        assert!(rec_frame_within_budget(176, 112)); // 112 + 64
        assert!(!rec_frame_within_budget(177, 112));
        assert!(rec_frame_within_budget(1_150, 1_024)); // 1_024 + 128
        assert!(!rec_frame_within_budget(1_153, 1_024));
    }
}
