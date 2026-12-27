// SPDX-License-Identifier: MPL-2.0
//! Recognises one counting copy loop: phis, compare, body with one load and one store.

use crate::fir::{BinOp, CmpOp, FTy, Func, Inst, Op, Term, Val};

/// An induction variable of the loop head that steps by one.
pub(super) struct Counter {
    pub phi: Val,
    next: Val,
    /// Value on entry. The primary counter starts at constant 0.
    pub start: Val,
}

/// One operand of the copy: `base + counter * esz`.
#[derive(Clone, Copy)]
pub(super) struct Operand {
    pub base: Val,
    /// Index into `CopyLoop::counters`; 0 is the primary one.
    pub counter: usize,
    /// The address instruction was `ptradd`, not `add`.
    pub is_ptradd: bool,
    pub ty: FTy,
    scale: i128,
}

pub(super) struct CopyLoop {
    pub pre: usize,
    pub head: usize,
    pub body: usize,
    pub exit: usize,
    /// Primary first.
    pub counters: Vec<Counter>,
    pub n: Val,
    pub src: Operand,
    pub dst: Operand,
    pub esz: u8,
}

pub(super) struct Context<'a> {
    pub f: &'a Func,
    pub preds: &'a [Vec<usize>],
    pub defblock: &'a [Option<usize>],
    pub dom: &'a crate::mem2reg::Dom,
}

/// Value of a constant, if the value is one.
fn const_of(f: &Func, v: Val) -> Option<i128> {
    f.blocks.iter().flat_map(|b| &b.insts).find(|i| i.dst == Some(v)).and_then(|i| match &i.op {
        Op::Const(c) => Some(i.ty.truncate(*c)),
        _ => None,
    })
}

/// How a body value relates to the counters.
#[derive(Clone, Copy)]
enum Index {
    /// `counter * scale`
    Scaled(usize, i128),
    Address(Operand),
}

struct Body<'a> {
    cx: &'a Context<'a>,
    counters: &'a [Counter],
    rel: Vec<(Val, Index)>,
    steps: Vec<Val>,
    load: Option<(Val, Val, FTy)>,
    store: Option<(Val, Val, FTy)>,
}

impl Body<'_> {
    fn counter_of(&self, v: Val) -> Option<usize> {
        self.counters.iter().position(|c| c.phi == v)
    }

    fn index_of(&self, v: Val) -> Option<Index> {
        self.rel.iter().find(|(x, _)| *x == v).map(|(_, r)| *r)
    }

    /// `counter + 1` on the back edge.
    fn is_step(&self, a: Val, b: Val, d: Val) -> bool {
        self.counters.iter().any(|c| {
            c.next == d && ((a == c.phi && const_of(self.cx.f, b) == Some(1)) || (b == c.phi && const_of(self.cx.f, a) == Some(1)))
        })
    }

    fn address(&self, inst: &Inst, a: Val, b: Val) -> Option<Operand> {
        let is_ptradd = matches!(inst.op, Op::PtrAdd { .. });
        let is_offset = |v: Val| self.counter_of(v).is_some() || self.index_of(v).is_some();
        let (base, off) = if !is_ptradd && is_offset(a) { (b, a) } else { (a, b) };
        if is_offset(base) {
            return None;
        }
        let (counter, scale) = match self.counter_of(off) {
            Some(c) => (c, 1),
            None => match self.index_of(off)? {
                Index::Scaled(c, k) => (c, k),
                Index::Address(_) => return None,
            },
        };
        Some(Operand { base, counter, is_ptradd, ty: inst.ty, scale })
    }

    fn scaled(&self, inst: &Inst) -> Option<Index> {
        match inst.op {
            Op::Bin(BinOp::Mul, a, b) => {
                let (x, k) = if self.counter_of(a).is_some() { (a, b) } else { (b, a) };
                Some(Index::Scaled(self.counter_of(x)?, const_of(self.cx.f, k)?))
            }
            Op::Bin(BinOp::Shl, a, b) => {
                let shift = const_of(self.cx.f, b)?;
                (0..=3).contains(&shift).then_some(())?;
                Some(Index::Scaled(self.counter_of(a)?, 1i128 << shift))
            }
            _ => None,
        }
    }

    /// `None`: the instruction has an effect the string instruction does not have.
    fn take(&mut self, inst: &Inst) -> Option<()> {
        match (&inst.op, inst.dst) {
            (Op::Bin(BinOp::Add, a, b), Some(d)) if self.is_step(*a, *b, d) => self.steps.push(d),
            (Op::Bin(BinOp::Add, a, b), Some(d)) | (Op::PtrAdd { base: a, off: b }, Some(d)) => {
                let address = self.address(inst, *a, *b)?;
                self.rel.push((d, Index::Address(address)));
            }
            (Op::Bin(..), Some(d)) => {
                let scaled = self.scaled(inst)?;
                self.rel.push((d, scaled));
            }
            (Op::Load { addr }, Some(d)) if self.load.is_none() && !inst.ty.is_float() => {
                self.load = Some((d, *addr, inst.ty));
            }
            (Op::Store { val, addr }, None) if self.store.is_none() && !inst.ty.is_float() => {
                self.store = Some((*val, *addr, inst.ty));
            }
            _ => return None,
        }
        Some(())
    }

    fn operand(&self, addr: Val, esz: u8) -> Option<Operand> {
        match self.index_of(addr)? {
            Index::Address(o) if o.scale == esz as i128 => Some(o),
            _ => None,
        }
    }

    /// The load/store pair as `(source, destination, element size)`.
    fn copy(&self) -> Option<(Operand, Operand, u8)> {
        let (loaded, from, lty) = self.load?;
        let (stored, to, sty) = self.store?;
        if stored != loaded || lty.bits() != sty.bits() || self.steps.len() != self.counters.len() {
            return None;
        }
        let esz = match lty.bits() {
            8 => 1u8,
            32 => 4,
            64 => 8,
            _ => return None,
        };
        let (src, dst) = (self.operand(from, esz)?, self.operand(to, esz)?);
        // A second counter that only tallies keeps the loop: the pass is about copies, not about counting.
        (1..self.counters.len()).all(|i| src.counter == i || dst.counter == i).then_some((src, dst, esz))
    }
}

struct Head {
    cond: Val,
    body: usize,
    exit: usize,
    pre: usize,
    n: Val,
    counters: Vec<Counter>,
}

/// Head: two-way phis, then an unsigned 64 bit `i < n`, then the branch.
fn head(cx: &Context, h: usize) -> Option<Head> {
    let block = &cx.f.blocks[h];
    let Term::BrCond { cond, then_bb, else_bb } = block.term else { return None };
    let (body, exit) = (then_bb as usize, else_bb as usize);
    if body >= cx.f.blocks.len() || exit >= cx.f.blocks.len() || body == h || exit == h || exit == body {
        return None;
    }
    let (compare, phis) = block.insts.split_last()?;
    let (i_val, n) = match &compare.op {
        Op::Cmp { op: CmpOp::Lt, ty, a, b }
            if compare.dst == Some(cond) && !ty.signed() && !ty.is_float() && ty.bits() == 64 =>
        {
            (*a, *b)
        }
        _ => return None,
    };
    let preds = &cx.preds[h];
    let pre = *preds.iter().find(|&&p| p != body)?;
    if preds.len() != 2 || !preds.contains(&body) || !matches!(cx.f.blocks[pre].term, Term::Br(t) if t as usize == h) {
        return None;
    }
    let mut counters = counters_of(phis, pre, body)?;
    let primary = counters.iter().position(|c| c.phi == i_val)?;
    counters.swap(0, primary);
    (const_of(cx.f, counters[0].start) == Some(0)).then_some(Head { cond, body, exit, pre, n, counters })
}

fn counters_of(phis: &[Inst], pre: usize, body: usize) -> Option<Vec<Counter>> {
    phis.iter()
        .map(|inst| {
            let Op::Phi { incoming } = &inst.op else { return None };
            let from = |block: usize| incoming.iter().find(|(q, _)| *q as usize == block).map(|(_, v)| *v);
            if incoming.len() != 2 || inst.ty.is_float() || inst.ty.bits() != 64 {
                return None;
            }
            Some(Counter { phi: inst.dst?, next: from(body)?, start: from(pre)? })
        })
        .collect()
}

/// Every operand the preheader needs is available there.
fn available(cx: &Context, pre: usize, v: Val) -> bool {
    (v as usize) < cx.f.params.len()
        || matches!(cx.defblock.get(v as usize).copied().flatten(), Some(db) if db == pre || cx.dom.has(pre, db))
}

/// Apart from the counters (which get an end value), nothing computed in the loop leaves it.
fn stays_inside(cx: &Context, h: &Head, head_block: usize) -> bool {
    let mut inner: Vec<Val> = vec![h.cond];
    inner.extend(cx.f.blocks[h.body].insts.iter().filter_map(|i| i.dst));
    let mut uses = Vec::new();
    for (bi, block) in cx.f.blocks.iter().enumerate().filter(|(bi, _)| *bi != h.body) {
        for inst in &block.insts {
            if bi == head_block && (matches!(inst.op, Op::Phi { .. }) || inst.dst == Some(h.cond)) {
                continue;
            }
            uses.clear();
            inst.op.uses(&mut uses);
            if uses.iter().any(|u| inner.contains(u)) {
                return false;
            }
        }
        let used_by_term = match &block.term {
            Term::BrCond { cond, .. } => inner.contains(cond) && !(bi == head_block && *cond == h.cond),
            Term::Switch { val, .. } | Term::Ret(Some(val)) => inner.contains(val),
            _ => false,
        };
        if used_by_term {
            return false;
        }
    }
    true
}

pub(super) fn pattern(cx: &Context, at: usize) -> Option<CopyLoop> {
    let h = head(cx, at)?;
    let block = &cx.f.blocks[h.body];
    if !matches!(block.term, Term::Br(t) if t as usize == at) || cx.preds[h.body] != [at] {
        return None;
    }
    let mut body = Body { cx, counters: &h.counters, rel: Vec::new(), steps: Vec::new(), load: None, store: None };
    for inst in &block.insts {
        body.take(inst)?;
    }
    let (src, dst, esz) = body.copy()?;
    let starts = h.counters.iter().map(|c| c.start);
    if !starts.chain([src.base, dst.base, h.n]).all(|v| available(cx, h.pre, v)) || !stays_inside(cx, &h, at) {
        return None;
    }
    // Short constant trip counts stay loops: the start-up cost of `rep` would not pay.
    if const_of(cx.f, h.n).is_some_and(|k| k < 16) {
        return None;
    }
    Some(CopyLoop { pre: h.pre, head: at, body: h.body, exit: h.exit, counters: h.counters, n: h.n, src, dst, esz })
}
