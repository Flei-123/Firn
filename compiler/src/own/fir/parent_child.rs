//! Children of a private object: `a = gc A { b: mkb() }`. A child that is
//! stored once, into a field of an object that never leaves the function, dies
//! with its parent. The flow follows loads of such fields back to the child, so
//! parent and children are freed together (`glue.rs`) after the last use of any
//! of them.
use super::flow::{Borrows, Flow, OTHER};
use super::index::{Bits, Index};
use super::prep::Prep;
use super::registry::{self, Drop};
use super::sites::Site;
use crate::fir::{FTy, Func, Inst, Op, Val};
use crate::fx::{HashMap, HashSet};

const PTR_BYTES: i128 = 8;
const MAX_DEPTH: usize = 8;

/// Block and instruction index.
type At = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub parent: usize,
    pub child: usize,
    pub off: i128,
    at: At,
}

#[derive(Clone, Default)]
pub(crate) struct Links {
    list: Vec<Link>,
    /// The field behind every address a load or store uses.
    fields: HashMap<Val, Field>,
}

/// Address of a field: `base + off`, `off` is unknown for a computed address.
#[derive(Clone, Copy)]
pub(crate) struct Field {
    base: Val,
    off: Option<i128>,
}

pub(crate) fn enabled() -> bool {
    std::env::var_os("FIRN_OWN_NO_LINKS").is_none()
}

impl Links {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn stored_at(&self, at: At) -> bool {
        self.list.iter().any(|l| l.at == at)
    }

    pub fn is_parent(&self, site: usize) -> bool {
        self.list.iter().any(|l| l.parent == site)
    }

    pub fn is_child(&self, site: usize) -> bool {
        self.list.iter().any(|l| l.child == site)
    }

    pub fn of(&self, parent: usize) -> impl Iterator<Item = &Link> + '_ {
        self.list.iter().filter(move |l| l.parent == parent)
    }

    /// `root` and everything that dies with it. The links form a forest.
    pub fn family(&self, root: usize) -> Vec<usize> {
        let mut out = vec![root];
        let mut i = 0;
        while i < out.len() {
            let more: Vec<usize> = self.of(out[i]).map(|l| l.child).filter(|c| !out.contains(c)).collect();
            out.extend(more);
            i += 1;
        }
        out
    }
}

fn field(f: &Func, ix: &Index, addr: Val) -> Field {
    let (mut base, mut off) = (addr, 0);
    while let Some(Op::PtrAdd { base: b, off: o }) = ix.op(f, base) {
        let Some(c) = ix.const_of(f, *o) else { return Field { base, off: None } };
        // The allocation itself is `block + header`, not a field address.
        if super::sites::fast_def(f, ix, *b, *o) {
            break;
        }
        base = *b;
        off += c;
    }
    Field { base, off: Some(off) }
}

fn fields(f: &Func, ix: &Index) -> HashMap<Val, Field> {
    let addrs = f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| match &i.op {
        Op::Load { addr } | Op::Store { addr, .. } => Some(*addr),
        _ => None,
    });
    addrs.map(|a| (a, field(f, ix, a))).collect()
}

/// The flow of `f` with its child links, if there are any that hold.
pub(crate) fn linked_flow(f: &Func, p: &Prep, plain: &Flow, br: &dyn Borrows) -> Option<Flow> {
    if !enabled() {
        return None;
    }
    let mut links = Links { list: candidates(f, p, plain), fields: HashMap::default() };
    if !links.is_empty() {
        links.fields = fields(f, &p.ix);
    }
    while !links.is_empty() {
        let fl = Flow::build_linked(f, p, br, links.clone());
        let before = links.list.len();
        links.list.retain(|l| holds(f, p, &fl, l));
        if links.list.len() == before {
            return Some(fl);
        }
    }
    None
}

fn candidates(f: &Func, p: &Prep, fl: &Flow) -> Vec<Link> {
    let mut list: Vec<Link> = Vec::new();
    let mut stores: HashMap<usize, usize> = HashMap::default();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            let Op::Store { addr, val } = &inst.op else { continue };
            if p.sl.access(*addr, inst.ty).is_some() {
                continue;
            }
            let Some(child) = site_of(fl, *val) else { continue };
            *stores.entry(child).or_insert(0) += 1;
            let to = field(f, &p.ix, *addr);
            let (Some(parent), Some(off)) = (site_of(fl, to.base), to.off) else { continue };
            let link = Link { parent, child, off, at: (bi, ii) };
            if inst.ty.bytes() as i128 == PTR_BYTES && fits(f, p, fl, &link, *val) {
                list.push(link);
            }
        }
    }
    list.retain(|l| stores[&l.child] == 1);
    let all = Links { list, fields: HashMap::default() };
    all.list.iter().filter(|l| !all.family(l.child).contains(&l.parent)).copied().collect()
}

fn site_of(fl: &Flow, v: Val) -> Option<usize> {
    fl.must(v).map(|s| s - 1 - fl.nparams)
}

fn fits(f: &Func, p: &Prep, fl: &Flow, l: &Link, val: Val) -> bool {
    let value = |k: usize| fl.sites[k] == Site::Value;
    if l.parent == l.child || l.off < 0 || !value(l.parent) || !value(l.child) || fl.drops[l.parent] != Drop::Block {
        return false;
    }
    let Some(defs) = single_alloc(f, &p.ix, fl, l.child) else { return false };
    allocated_here(f, fl, l.parent) && comes_from(f, p, &defs, val, MAX_DEPTH) && !runs_twice(&p.ix, l.at.0, &defs)
}

fn defs_of(fl: &Flow, site: usize) -> Vec<At> {
    fl.site_at.iter().filter(|(_, &k)| k == site).map(|(&at, _)| at).collect()
}

fn allocated_here(f: &Func, fl: &Flow, site: usize) -> bool {
    defs_of(fl, site).iter().all(|&(b, i)| match &f.blocks[b].insts[i].op {
        Op::Call { name, .. } => registry::is_gc_alloc(name),
        op => matches!(op, Op::PtrAdd { .. }),
    })
}

/// The definitions of a site that is one allocation: a call, with at most one
/// inline fast path that meets it in the next block.
fn single_alloc(f: &Func, ix: &Index, fl: &Flow, site: usize) -> Option<Vec<At>> {
    let defs = defs_of(fl, site);
    let calls = defs.iter().filter(|(b, i)| matches!(f.blocks[*b].insts[*i].op, Op::Call { .. })).count();
    let joined = defs.len() == 1 || (defs.len() == 2 && ix.succs[defs[0].0].len() == 1 && ix.succs[defs[0].0] == ix.succs[defs[1].0]);
    (calls == 1 && joined).then_some(defs)
}

/// Is `v` a fresh result of `defs` or null, without a detour over an older one?
fn comes_from(f: &Func, p: &Prep, defs: &[At], v: Val, depth: usize) -> bool {
    let ix = &p.ix;
    let at = ix.def_of(v as usize);
    if at.is_some_and(|at| defs.contains(&at)) {
        return true;
    }
    match ix.op(f, v) {
        _ if depth == 0 => false,
        Some(Op::Const(0)) => true,
        Some(Op::Phi { incoming }) => incoming.iter().all(|(_, x)| comes_from(f, p, defs, *x, depth - 1)),
        Some(Op::Load { addr }) => at.is_some_and(|at| fresh_cell(f, p, defs, *addr, at, depth - 1)),
        _ => false,
    }
}

/// Does the private cell behind `addr` hold a fresh result at `load`? Every
/// path from an allocation to the load has to pass a store of a fresh value,
/// or the load could still see the object of the round before.
fn fresh_cell(f: &Func, p: &Prep, defs: &[At], addr: Val, load: At, depth: usize) -> bool {
    let Some(cell) = p.sl.access(addr, FTy::Ptr).filter(|a| a.strong).map(|a| a.cell) else { return false };
    let mut fresh: Vec<At> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            let Op::Store { addr, val } = &inst.op else { continue };
            if p.sl.access(*addr, inst.ty).is_some_and(|a| a.cell == cell) {
                if inst.ty != FTy::Ptr || !(same_cell_load(f, p, *val, cell) || comes_from(f, p, defs, *val, depth)) {
                    return false;
                }
                fresh.push((bi, ii));
            }
        }
    }
    fresh.retain(|&(b, i)| !matches!(&f.blocks[b].insts[i].op, Op::Store { val, .. } if same_cell_load(f, p, *val, cell)));
    !defs.iter().any(|&d| reaches(f, &p.ix, d, load, &fresh))
}

/// Writing a cell back to itself changes nothing: neither fresh nor stale.
fn same_cell_load(f: &Func, p: &Prep, v: Val, cell: usize) -> bool {
    matches!(p.ix.op(f, v), Some(Op::Load { addr }) if p.sl.access(*addr, FTy::Ptr).is_some_and(|a| a.strong && a.cell == cell))
}

/// Is there a path from behind `from` to `to` that passes none of `stops`?
fn reaches(f: &Func, ix: &Index, from: At, to: At, stops: &[At]) -> bool {
    let mut seen: HashSet<usize> = HashSet::default();
    let mut work = vec![(from.0, from.1 + 1)];
    while let Some((b, start)) = work.pop() {
        let end = f.blocks[b].insts.len();
        let stop = stops.iter().filter(|s| s.0 == b && s.1 >= start).map(|s| s.1).min().unwrap_or(end);
        if to.0 == b && to.1 >= start && to.1 < stop {
            return true;
        }
        if stop == end {
            work.extend(ix.succs[b].iter().filter(|&&n| seen.insert(n)).map(|&n| (n, 0)));
        }
    }
    false
}

/// Can block `b` run again without a new allocation in between? The same child
/// would then sit in two parents.
fn runs_twice(ix: &Index, b: usize, defs: &[At]) -> bool {
    let mut seen: HashSet<usize> = defs.iter().map(|d| d.0).collect();
    let mut stack: Vec<usize> = if seen.contains(&b) { Vec::new() } else { ix.succs[b].clone() };
    while let Some(x) = stack.pop() {
        if x == b {
            return true;
        }
        if seen.insert(x) {
            stack.extend(ix.succs[x].iter().copied());
        }
    }
    false
}

fn holds(f: &Func, p: &Prep, fl: &Flow, l: &Link) -> bool {
    let gone = |k: usize| fl.escaped.get(fl.seed_of_site(k)) || fl.ret_may.get(fl.seed_of_site(k));
    !gone(l.child) && !gone(l.parent) && !overwritten(f, p, fl, l)
}

/// Is something else than null or a linked child written to the field?
fn overwritten(f: &Func, p: &Prep, fl: &Flow, l: &Link) -> bool {
    let seed = fl.seed_of_site(l.parent);
    f.blocks.iter().enumerate().any(|(bi, b)| {
        b.insts.iter().enumerate().any(|(ii, inst)| {
            let Op::Store { addr, val } = &inst.op else { return false };
            if !fl.may[*addr as usize].get(seed) || fl.links.stored_at((bi, ii)) {
                return false;
            }
            p.sl.access(*addr, inst.ty).is_none() && !is_null(f, &p.ix, *val) && fl.touches(*addr, inst, l.off)
        })
    })
}

fn is_null(f: &Func, ix: &Index, v: Val) -> bool {
    ix.const_of(f, v) == Some(0)
}

impl Flow {
    fn touches(&self, addr: Val, inst: &Inst, off: i128) -> bool {
        match self.links.fields.get(&addr) {
            Some(Field { base, off: Some(o) }) if !self.derived[*base as usize] => *o < off + PTR_BYTES && off < o + inst.ty.bytes() as i128,
            _ => true,
        }
    }

    /// A load through a linked parent may yield the children in that field.
    pub(super) fn linked_load(&self, f: &Func, addr: Val, inst: &Inst, at: At, acc: &mut Bits) {
        if self.reads_new_block(f, addr, at) {
            return;
        }
        for s in self.may[addr as usize].iter().filter(|s| *s > self.nparams) {
            let parent = s - 1 - self.nparams;
            self.links.of(parent).filter(|l| self.touches(addr, inst, l.off)).for_each(|l| acc.set(self.seed_of_site(l.child)));
        }
    }

    /// The inline allocation reads the free list link in word 0 of the block it
    /// takes. No child was stored there yet.
    fn reads_new_block(&self, f: &Func, addr: Val, (b, i): At) -> bool {
        let Some(field) = self.links.fields.get(&addr) else { return false };
        let insts = &f.blocks[b].insts;
        let Some(def) = insts[..i].iter().rposition(|x| x.dst == Some(field.base)) else { return false };
        self.site_at.contains_key(&(b, def)) && !(def..i).any(|k| self.links.stored_at((b, k)))
    }

    /// May the callee keep a child it reaches through this argument?
    pub(super) fn leaks_children(&self, br: &dyn Borrows, name: Option<&str>, arg: usize, v: Val) -> bool {
        let linked = self.may[v as usize].iter().any(|s| s != OTHER && s > self.nparams && self.links.is_parent(s - 1 - self.nparams));
        linked && !name.is_some_and(|n| br.deep_borrows(n, arg))
    }

    /// Does an object of `site` survive into the next round of a loop? Its
    /// frees belong to `carried_deaths`, which frees single blocks.
    pub(super) fn loop_carried(&self, f: &Func, site: usize) -> bool {
        let Some(lb) = self.labels.as_ref() else { return false };
        let seed = self.seed_of_site(site);
        f.blocks.iter().enumerate().any(|(bi, b)| {
            b.insts.iter().map_while(|i| if let Op::Phi { incoming } = &i.op { Some(incoming) } else { None }).flatten().any(|(p, v)| {
                self.may[*v as usize].get(seed) && lb.block_of(*p).is_some_and(|from| lb.ages(from, bi))
            })
        })
    }
}
