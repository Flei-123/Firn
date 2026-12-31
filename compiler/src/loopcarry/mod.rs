// SPDX-License-Identifier: MPL-2.0
//! `loopcarry` -- a value one iteration leaves in memory for the next one stays
//! in a register (predictive commoning).
//!
//! ```firn
//! while i < n { a[i] = (a[i - 1] + a[i]) & 1023; i += 1 }
//! ```
//!
//! `a[i - 1]` is what the iteration before stored to `a[i]`. Read back from
//! memory it costs a store-to-load forward (4 to 5 cycles) in a chain through
//! all iterations. The pass replaces the load by a phi of the loop head:
//!
//! 1. The address of a load is a linear form (`linear.rs`). With every head phi
//!    replaced by its value at the latch it is the address of the NEXT
//!    iteration, in values of this one.
//! 2. A forward walk over the body (`cell.rs`) finds the value memory holds
//!    there at the latch: the last load or store of exactly that address, a phi
//!    where paths meet, nothing behind a write that may overlap.
//! 3. No write lies between the loop head and the load.
//! 4. The first iteration loads in the preheader. That load is one the program
//!    would do as well: the load stands in the head, in front of anything that
//!    can trap, or it reads a static or a stack slot, which always exist. A loop
//!    that tests at the top is rotated for it (`promote::rotate_loops`).
//!
//! A load whose address does not move is taken only if the loop stores the
//! value itself; a loop that waits for another thread keeps its load.

mod cell;
mod linear;
mod shape;

use crate::fir::{BlockId, Func, Inst, Op, Val};
use crate::fx::{HashMap, HashSet};
use crate::loadcse::{has_memory_effect, Facts, Root};
use crate::mem2reg::untouchable_uses;
use cell::{Cell, Content};
use linear::Forms;
use shape::Shape;

/// Each value occupies a register through the whole loop.
const MAX_PER_LOOP: usize = 3;

/// Heads of the loops that have such a load below their top test.
pub(crate) fn wants_rotation(f: &Func) -> HashSet<usize> {
    let mut heads = HashSet::default();
    if !has_loads(f) {
        return heads;
    }
    let forms = Forms::new(f);
    let kept = kept_values(f);
    let mut facts = None;
    for s in shape::innermost(f) {
        let facts = facts.get_or_insert_with(|| crate::loadcse::analyse(f));
        let body = Body::new(f, &s, &forms, facts, &kept);
        if body.loads().any(|l| !body.runs_first(&l) && body.below_the_test(&l) && body.carried(&l).is_some()) {
            heads.insert(s.head);
        }
    }
    heads
}

/// Yields the number of loads replaced.
pub(crate) fn run(f: &mut Func) -> usize {
    if !has_loads(f) {
        return 0;
    }
    // The pass adds no blocks, so the shapes stay valid.
    let shapes = shape::innermost(f);
    let mut done = 0;
    for _ in 0..MAX_PER_LOOP {
        let plans = plans(f, &shapes);
        if plans.is_empty() {
            break;
        }
        done += plans.len();
        let mut renamed: HashMap<Val, Val> = HashMap::default();
        for p in plans {
            p.apply(f, &mut renamed);
        }
        crate::mem2reg::replace_uses(f, &renamed);
    }
    done
}

/// Values `replace_uses` leaves alone: a load that yields one has to stay.
fn kept_values(f: &Func) -> HashSet<Val> {
    let mut kept = untouchable_uses(f);
    kept.extend(f.secret.iter().copied());
    kept
}

fn has_loads(f: &Func) -> bool {
    f.blocks.iter().flat_map(|b| &b.insts).any(|i| matches!(i.op, Op::Load { .. }))
}

/// At most one load per loop: the next one may read what this one leaves.
fn plans(f: &Func, shapes: &[Shape]) -> Vec<Plan> {
    if shapes.is_empty() {
        return Vec::new();
    }
    let forms = Forms::new(f);
    let facts = crate::loadcse::analyse(f);
    let kept = kept_values(f);
    let plan = |s: &Shape| {
        let body = Body::new(f, s, &forms, &facts, &kept);
        let found = body.loads().find_map(|load| {
            let entry = body.entry_address(&load)?;
            let (cell, content) = body.carried(&load)?;
            Some(Plan { load, entry, merges: cell.merges(), content, pre: s.pre, latch: s.latch, head: s.head })
        });
        found
    };
    shapes.iter().filter_map(plan).collect()
}

#[derive(Clone, Copy)]
struct LoadAt {
    block: usize,
    index: usize,
    addr: Val,
    dst: Val,
}

struct Body<'a, 'f> {
    f: &'f Func,
    kept: &'a HashSet<Val>,
    s: &'a Shape,
    forms: &'a Forms<'f>,
    facts: &'a Facts,
    inside: HashMap<Val, &'f Inst>,
}

impl<'a, 'f> Body<'a, 'f> {
    fn new(f: &'f Func, s: &'a Shape, forms: &'a Forms<'f>, facts: &'a Facts, kept: &'a HashSet<Val>) -> Body<'a, 'f> {
        let insts = s.order.iter().flat_map(|b| &f.blocks[*b].insts);
        Body { f, kept, s, forms, facts, inside: insts.filter_map(|i| Some((i.dst?, i))).collect() }
    }

    /// The loads no write of the same iteration precedes.
    fn loads(&self) -> impl Iterator<Item = LoadAt> + '_ {
        self.untouched_blocks().into_iter().flat_map(move |block| {
            let insts = self.f.blocks[block].insts.iter().enumerate();
            insts.take_while(|(_, i)| !has_memory_effect(&i.op)).filter_map(move |(index, i)| match (&i.op, i.dst) {
                (Op::Load { addr }, Some(dst)) if cell::fits(i.ty) && !self.kept.contains(&dst) => Some(LoadAt { block, index, addr: *addr, dst }),
                _ => None,
            })
        })
    }

    /// The head and the blocks reached from it only through blocks that write
    /// nothing.
    fn untouched_blocks(&self) -> Vec<usize> {
        let mut clean = vec![self.s.head];
        for &b in &self.s.order[1..] {
            let quiet = |p: &usize| clean.contains(p) && !self.f.blocks[*p].insts.iter().any(|i| has_memory_effect(&i.op));
            if self.s.preds[b].iter().all(quiet) {
                clean.push(b);
            }
        }
        clean
    }

    fn head_phi(&self, v: Val) -> Option<&'f Vec<(BlockId, Val)>> {
        self.f.blocks[self.s.head].insts.iter().find_map(|i| match &i.op {
            Op::Phi { incoming } if i.dst == Some(v) => Some(incoming),
            _ => None,
        })
    }

    fn from_block(&self, phi: &[(BlockId, Val)], block: usize) -> Option<Val> {
        phi.iter().find(|(b, _)| *b as usize == block).map(|(_, v)| *v)
    }

    fn defined_inside(&self, v: Val) -> Option<&'f Inst> {
        self.inside.get(&v).copied()
    }

    /// What memory holds at the latch for the load of the next iteration.
    fn carried(&self, l: &LoadAt) -> Option<(Cell<'_>, Content)> {
        let now = self.forms.of(l.addr);
        let next = now.map(|v| match self.head_phi(v) {
            Some(phi) => Some(self.forms.of(self.from_block(phi, self.s.latch)?)),
            None => self.defined_inside(v).is_none().then(|| self.forms.of(v)),
        })?;
        let root = self.facts.locate(l.addr).root;
        let mut cell = Cell::new(self.f, self.forms, self.facts, root, next, self.f.val_ty(l.dst));
        let content = cell.at_the_end(self.s)?;
        let moves = cell.address() != &now;
        (moves || cell.is_stored(&content)).then_some((cell, content))
    }

    fn always_exists(&self, l: &LoadAt) -> bool {
        let place = self.facts.locate(l.addr);
        place.off == Some(0) && matches!(place.root, Root::Global(_)) || matches!(place.root, Root::Alloca(_)) && place.off.is_some()
    }

    /// Runs in every iteration before anything can trap or be observed.
    fn runs_first(&self, l: &LoadAt) -> bool {
        l.block == self.s.head && {
            let own = self.address_inside(l.addr);
            let before = &self.f.blocks[l.block].insts[..l.index];
            before.iter().all(|i| !can_trap(&i.op) || i.dst.is_some_and(|d| own.contains(&d)))
        }
    }

    /// `l` would run first if the test at the top stood at the bottom.
    fn below_the_test(&self, l: &LoadAt) -> bool {
        let head = &self.f.blocks[self.s.head];
        let inside = head.term.successors().iter().filter(|s| self.s.order.contains(&(**s as usize))).count();
        inside == 1
            && self.s.order.get(1) == Some(&l.block)
            && self.s.preds[l.block] == [self.s.head]
            && !self.f.blocks[l.block].insts[..l.index].iter().any(|i| can_trap(&i.op) && !linear::is_linear(i))
    }

    /// The instructions of the body that compute `addr`, operands first.
    fn address_inside(&self, addr: Val) -> Vec<Val> {
        let mut out: Vec<Val> = Vec::new();
        self.collect(addr, &mut out);
        out
    }

    fn collect(&self, v: Val, out: &mut Vec<Val>) {
        let Some(i) = self.defined_inside(v).filter(|_| !out.contains(&v)) else { return };
        if !matches!(i.op, Op::Phi { .. }) {
            let mut uses = Vec::new();
            i.op.uses(&mut uses);
            uses.into_iter().for_each(|u| self.collect(u, out));
        }
        out.push(v);
    }

    /// How the preheader computes the address of the first iteration.
    fn entry_address(&self, l: &LoadAt) -> Option<EntryAddress> {
        let mut entry = EntryAddress { phis: Vec::new(), insts: Vec::new() };
        for v in self.address_inside(l.addr) {
            let i = self.defined_inside(v)?;
            match &i.op {
                Op::Phi { .. } => entry.phis.push((v, self.from_block(self.head_phi(v)?, self.s.pre)?)),
                _ if linear::is_linear(i) => entry.insts.push(i.clone()),
                _ => return None,
            }
        }
        let traps = entry.insts.iter().any(|i| can_trap(&i.op));
        (self.runs_first(l) || self.always_exists(l) && !traps).then_some(entry)
    }
}

fn can_trap(op: &Op) -> bool {
    use crate::fir::BinOp;
    matches!(
        op,
        Op::CheckedBin { .. }
            | Op::CheckedDiv { .. }
            | Op::CheckedCast { .. }
            | Op::CheckedIdx { .. }
            | Op::CheckedIdxV { .. }
            | Op::Bin(BinOp::Div | BinOp::Rem, ..)
    )
}

struct EntryAddress {
    /// Head phis and what they are on entry.
    phis: Vec<(Val, Val)>,
    insts: Vec<Inst>,
}

struct Plan {
    load: LoadAt,
    entry: EntryAddress,
    merges: Vec<cell::Merge>,
    content: Content,
    pre: usize,
    latch: usize,
    head: usize,
}

impl Plan {
    /// Replaces the load by the phi. The caller still has to replace the uses
    /// of every value in `renamed`, which plans of other loops may mention.
    fn apply(self, f: &mut Func, renamed: &mut HashMap<Val, Val>) {
        let ty = f.val_ty(self.load.dst);
        let first = self.first_load(f, renamed);
        let placed: HashMap<usize, Val> = self.merges.iter().map(|m| (m.block, f.new_val_pub(ty))).collect();
        let value = |c: &Content| match c {
            Content::Value { val, .. } => *renamed.get(val).unwrap_or(val),
            Content::Merged(b) => placed[b],
        };
        let phi = |dst: Val, mut incoming: Vec<(BlockId, Val)>| {
            incoming.sort_by_key(|e| e.0);
            Inst::new(Some(dst), ty, Op::Phi { incoming })
        };
        let ends = vec![(self.pre as BlockId, first), (self.latch as BlockId, value(&self.content))];
        f.blocks[self.load.block].insts.remove(self.load.index);
        for m in &self.merges {
            let incoming = m.incoming.iter().map(|(b, c)| (*b as BlockId, value(c))).collect();
            f.blocks[m.block].insts.insert(0, phi(placed[&m.block], incoming));
        }
        let carried = f.new_val_pub(ty);
        f.blocks[self.head].insts.insert(0, phi(carried, ends));
        renamed.insert(self.load.dst, carried);
    }

    fn first_load(&self, f: &mut Func, renamed: &HashMap<Val, Val>) -> Val {
        let mut map = renamed.clone();
        map.extend(self.entry.phis.iter().map(|(phi, v)| (*phi, *renamed.get(v).unwrap_or(v))));
        let mut load = f.blocks[self.load.block].insts[self.load.index].clone();
        load.op = Op::Load { addr: self.load.addr };
        for mut copy in self.entry.insts.iter().cloned().chain([load]) {
            crate::promote::for_each_use_mut(&mut copy.op, |v| *v = *map.get(v).unwrap_or(v));
            let dst = f.new_val_pub(copy.ty);
            map.extend(copy.dst.replace(dst).map(|old| (old, dst)));
            f.blocks[self.pre].insts.push(copy);
        }
        map[&self.load.dst]
    }
}
