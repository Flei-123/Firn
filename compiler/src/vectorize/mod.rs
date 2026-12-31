// SPDX-License-Identifier: MPL-2.0

mod alias;
mod build;
mod emit;
mod exit;
mod guard;
mod linear;
mod ops;
mod wide;

use crate::fir::{BinOp, CmpOp, FTy, Func, Op, Term, Val};
use crate::fx::{HashMap, HashSet};
use crate::vectorize::guard::Overflow;
use crate::vectorize::linear::Linear;
use crate::vectorize::ops::{lane_op, LaneOp};

const MAX_CHAIN: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Cls {
    Inv,
    Iv(i128),
    Idx(i128, u64),
    Addr(Val, i128, u64),
    /// Grows by this factor per iteration, see `linear.rs`.
    Linear(u64),
    Vec,
    Acc,
    AccNext,
}

#[derive(Clone, Debug)]
pub(crate) struct Test {
    pub pos: usize,
    pub n: Val,
    pub e: i128,
    pub r: bool,
    pub ty: FTy,
}

#[derive(Clone, Debug)]
pub(crate) struct Acc {
    pub phi: Val,
    pub init: Val,
    pub op: BinOp,
    pub ty: FTy,
    /// The addition panics on overflow.
    pub checked: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct IvPhi {
    pub phi: Val,
    pub init: Val,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Key {
    pub base: Val,
    pub c: i128,
    pub e: u64,
}

#[derive(Clone, Debug)]
pub(crate) enum Step {
    Load { dst: Val, key: usize },
    Bin { dst: Val, op: LaneOp, a: Val, b: Val },
    Store { key: usize, val: Val },
    AccUpd { acc: usize, x: Val },
    /// The check of the `Bin` before it, `r = a op b`.
    Overflow { kind: Overflow, a: Val, b: Val, r: Val },
    /// The check of the `AccUpd` behind it: `x` is added to the sum.
    Bounded { acc: usize, x: Val },
}

pub(crate) struct Plan {
    pub h: usize,
    pub p: usize,
    pub chain: Vec<usize>,
    pub s: i128,
    pub ivs: Vec<IvPhi>,
    pub tests: Vec<Test>,
    pub accs: Vec<Acc>,
    pub steps: Vec<Step>,
    pub keys: Vec<Key>,
    pub store_keys: Vec<usize>,
    /// The linear values that are used in lanes.
    pub linear: Vec<Linear>,
    pub inv_loads: Vec<Val>,
    pub ebits: u32,
    pub rep: HashMap<Val, Val>,
    pub defs: HashMap<Val, (usize, usize)>,
    pub consts: HashMap<Val, i128>,
    pub cls: HashMap<Val, Cls>,
    pub ity: FTy,
}

impl Plan {
    /// Whether the scalar loop has checks that the vector loop has to repeat.
    pub(crate) fn guarded(&self) -> bool {
        self.steps.iter().any(|st| matches!(st, Step::Overflow { .. } | Step::Bounded { .. }))
    }
}

/// A two-operand instruction, and whether it panics on overflow.
fn binary(op: &Op) -> Option<(BinOp, Val, Val, bool)> {
    match op {
        Op::Bin(op, a, b) => Some((*op, *a, *b, false)),
        Op::CheckedBin { op, a, b, .. } => Some((*op, *a, *b, true)),
        _ => None,
    }
}

pub(crate) fn elem_bits(ty: FTy) -> Option<u32> {
    match ty {
        FTy::I64 | FTy::U64 | FTy::F64 => Some(64),
        FTy::I32 | FTy::U32 | FTy::F32 => Some(32),
        FTy::I8 | FTy::U8 => Some(8),
        _ => None,
    }
}

fn iv_ty(ty: FTy) -> bool {
    matches!(ty, FTy::U64 | FTy::I64 | FTy::I32)
}

fn ty_bounds(ty: FTy) -> (i128, i128) {
    match ty {
        FTy::I32 => (i32::MIN as i128, i32::MAX as i128),
        FTy::I64 => (i64::MIN as i128, i64::MAX as i128),
        _ => (0, u64::MAX as i128),
    }
}

/// A sum of floats depends on its order, and bytes are never summed up in a byte.
fn reducible(op: BinOp, ty: FTy) -> bool {
    matches!(op, BinOp::Add | BinOp::Xor | BinOp::Or | BinOp::And)
        && matches!(ty, FTy::I64 | FTy::U64 | FTy::I32 | FTy::U32)
}

pub fn run(f: &mut Func) -> usize {
    if !crate::target::native_machine() {
        return 0;
    }
    if std::env::var_os("FIRN_NO_VECTORIZE").is_some() || crate::pgo::weights::func_cold(f) {
        return 0;
    }
    let original = f.blocks.len();
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return 0;
    }
    let mut count = 0;
    let mut tried: HashSet<usize> = HashSet::default();
    loop {
        let preds = predecessors(f);
        let mut found = None;
        for h in 0..original.min(f.blocks.len()) {
            if tried.contains(&h) {
                continue;
            }
            tried.insert(h);
            if let Some(plan) = analyze(f, &preds, h) {
                found = Some(plan);
                break;
            }
        }
        match found {
            Some(plan) => {
                if crate::vectorize::emit::apply(f, &plan) {
                    count += 1;
                }
            }
            None => break,
        }
    }
    count
}

fn predecessors(f: &Func) -> Vec<Vec<usize>> {
    let nb = f.blocks.len();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); nb];
    for (i, b) in f.blocks.iter().enumerate() {
        b.term.for_each_succ(|s| {
            let s = s as usize;
            if s < nb && !preds[s].contains(&i) {
                preds[s].push(i);
            }
        });
    }
    preds
}

fn const_map(f: &Func) -> HashMap<Val, i128> {
    let mut m = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let (Op::Const(k), Some(d)) = (&i.op, i.dst) {
                m.insert(d, *k);
            }
        }
    }
    m
}

struct Chain {
    blocks: Vec<usize>,
    p: usize,
    tests: Vec<(usize, Val, bool)>,
}

fn find_chain(f: &Func, preds: &[Vec<usize>], h: usize) -> Option<Chain> {
    if preds[h].len() != 2 {
        return None;
    }
    let mut blocks = vec![h];
    let mut tests = Vec::new();
    let mut cur = h;
    let latch;
    loop {
        match &f.blocks[cur].term {
            Term::Br(t) => {
                let t = *t as usize;
                if t == h {
                    latch = cur;
                    break;
                }
                if blocks.contains(&t) || preds[t].len() != 1 || blocks.len() >= MAX_CHAIN {
                    return None;
                }
                blocks.push(t);
                cur = t;
            }
            Term::BrCond { cond, then_bb, else_bb } => {
                let (t, e) = (*then_bb as usize, *else_bb as usize);
                if t == h && !blocks.contains(&e) && e != h {
                    tests.push((cur, *cond, true));
                    latch = cur;
                    break;
                }
                if !blocks.contains(&t) && t != h && preds[t].len() == 1 && !blocks.contains(&e) && e != h && blocks.len() < MAX_CHAIN {
                    tests.push((cur, *cond, false));
                    blocks.push(t);
                    cur = t;
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if tests.is_empty() {
        return None;
    }
    let p = *preds[h].iter().find(|&&x| x != latch)?;
    if blocks.contains(&p) || !preds[h].contains(&latch) {
        return None;
    }
    if !matches!(f.blocks[p].term, Term::Br(t) if t as usize == h) {
        return None;
    }
    Some(Chain { blocks, p, tests })
}

fn analyze(f: &Func, preds: &[Vec<usize>], h: usize) -> Option<Plan> {
    let ch = find_chain(f, preds, h)?;
    let consts = const_map(f);
    let npar = f.params.len();
    let mut defs: HashMap<Val, (usize, usize)> = HashMap::default();
    for (pos, &b) in ch.blocks.iter().enumerate() {
        for (ii, i) in f.blocks[b].insts.iter().enumerate() {
            if let Some(d) = i.dst {
                defs.insert(d, (pos, ii));
            }
            if pos > 0 && matches!(i.op, Op::Phi { .. }) {
                return None;
            }
        }
    }
    let latch = *ch.blocks.last().unwrap();
    let mut cls: HashMap<Val, Cls> = HashMap::default();
    let mut ivs: Vec<IvPhi> = Vec::new();
    let mut accs: Vec<Acc> = Vec::new();
    let mut phis: Vec<(Val, FTy, Val, Val)> = Vec::new();
    for i in &f.blocks[h].insts {
        if let Op::Phi { incoming } = &i.op {
            if incoming.len() != 2 {
                return None;
            }
            let init = incoming.iter().find(|(b, _)| *b as usize == ch.p)?.1;
            let back = incoming.iter().find(|(b, _)| *b as usize == latch)?.1;
            phis.push((i.dst?, i.ty, init, back));
        }
    }
    let mut s: Option<i128> = None;
    let mut ity: Option<FTy> = None;
    for &(phi, ty, init, back) in &phis {
        if !iv_ty(ty) || ity.map_or(false, |t| t != ty) {
            continue;
        }
        let k = match consts.get(&init) {
            Some(k) => *k,
            None => continue,
        };
        let is_inc = match defs.get(&back) {
            Some(&(pos, ii)) => match &f.blocks[ch.blocks[pos]].insts[ii].op {
                Op::Bin(BinOp::Add, a, b) => {
                    (*a == phi && consts.get(b) == Some(&1)) || (*b == phi && consts.get(a) == Some(&1))
                }
                _ => false,
            },
            None => false,
        };
        if !is_inc {
            continue;
        }
        ity = Some(ty);
        let base = *s.get_or_insert(k);
        cls.insert(phi, Cls::Iv(k - base));
        ivs.push(IvPhi { phi, init });
    }
    let s = s?;
    let ity = ity?;
    if ity != FTy::U64 && std::env::var_os("FIRN_NO_VEC_SIGNED").is_some() {
        return None;
    }
    let (ty_min, ty_max) = ty_bounds(ity);
    let mut c_lo: i128 = 0;
    let mut c_hi: i128 = 0;
    let mut changed = true;
    while changed {
        changed = false;
        for &(phi, ty, init, back) in &phis {
            if cls.contains_key(&phi) || ty != ity {
                continue;
            }
            if let (Some(Cls::Iv(cb)), Some(&k)) = (cls.get(&back).copied(), consts.get(&init)) {
                if k - s == cb - 1 {
                    cls.insert(phi, Cls::Iv(cb - 1));
                    ivs.push(IvPhi { phi, init });
                    changed = true;
                }
            }
        }
    }
    let mut acc_back: HashMap<Val, usize> = HashMap::default();
    for &(phi, ty, init, back) in &phis {
        if cls.contains_key(&phi) {
            continue;
        }
        let (pos, ii) = *defs.get(&back)?;
        let (op, checked) = match binary(&f.blocks[ch.blocks[pos]].insts[ii].op)? {
            (op, a, b, checked) if reducible(op, ty) && (a == phi || b == phi) && a != b => (op, checked),
            _ => return None,
        };
        if checked && op != BinOp::Add {
            return None;
        }
        if defs.contains_key(&init) {
            return None;
        }
        cls.insert(phi, Cls::Acc);
        acc_back.insert(back, accs.len());
        accs.push(Acc { phi, init, op, ty, checked });
    }
    let mut counts: HashMap<Val, usize> = HashMap::default();
    let mut buf = Vec::new();
    for &b in &ch.blocks {
        for i in &f.blocks[b].insts {
            if matches!(i.op, Op::Phi { .. }) {
                continue;
            }
            buf.clear();
            i.op.uses(&mut buf);
            for u in &buf {
                *counts.entry(*u).or_insert(0) += 1;
            }
        }
    }
    let cond_set: HashMap<Val, (usize, bool)> = ch.tests.iter().map(|&(b, c, r)| (c, (b, r))).collect();
    let pos_of_block: HashMap<usize, usize> = ch.blocks.iter().enumerate().map(|(i, &b)| (b, i)).collect();

    let mut keys: Vec<Key> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    let mut store_keys: Vec<usize> = Vec::new();
    let mut tests: Vec<Test> = Vec::new();
    let mut linear: Vec<Linear> = Vec::new();
    let mut inv_loads: Vec<Val> = Vec::new();
    let mut rep: HashMap<Val, Val> = HashMap::default();
    let mut load_canon: HashMap<(Val, u32, bool), Val> = HashMap::default();
    let mut ebits: Option<u32> = None;
    let mut set_bits = |ty: FTy, ebits: &mut Option<u32>| -> Option<()> {
        let b = elem_bits(ty)?;
        if let Some(e) = *ebits {
            if e != b {
                return None;
            }
        }
        *ebits = Some(b);
        Some(())
    };
    let canon = |rep: &HashMap<Val, Val>, v: Val| -> Val { rep.get(&v).copied().unwrap_or(v) };
    let get = |cls: &HashMap<Val, Cls>, v: Val| -> Cls {
        if (v as usize) < npar {
            return Cls::Inv;
        }
        cls.get(&v).copied().unwrap_or(Cls::Inv)
    };
    for (pos, &b) in ch.blocks.iter().enumerate() {
        for i in &f.blocks[b].insts {
            let d = match i.dst {
                Some(d) => d,
                None => {
                    if let Op::Store { addr, val } = &i.op {
                        let ak = get(&cls, *addr);
                        let vc = linear::as_lanes(&mut linear, *val, get(&cls, *val));
                        let (base, c, e) = match ak {
                            Cls::Addr(b, c, e) => (b, c, e),
                            _ => return None,
                        };
                        if !matches!(vc, Cls::Vec | Cls::Inv) {
                            return None;
                        }
                        let vty = f.val_types.get(*val as usize).copied()?;
                        set_bits(vty, &mut ebits)?;
                        if i.ty != vty || u64::from(elem_bits(vty)? / 8) != e {
                            return None;
                        }
                        let k = intern(&mut keys, Key { base, c, e });
                        store_keys.push(k);
                        steps.push(Step::Store { key: k, val: *val });
                        continue;
                    }
                    return None;
                }
            };
            match &i.op {
                Op::Phi { .. } => {}
                Op::Const(_) => {
                    cls.insert(d, Cls::Inv);
                }
                Op::Cmp { op: CmpOp::Lt, ty: cty, a, b } if *cty == ity && cond_set.contains_key(&d) => {
                    let e = match get(&cls, *a) {
                        Cls::Iv(e) => e,
                        _ => return None,
                    };
                    if get(&cls, *b) != Cls::Inv {
                        return None;
                    }
                    let (tb, r) = cond_set[&d];
                    if pos_of_block[&tb] != pos {
                        return None;
                    }
                    if let Some(&(npos, _)) = defs.get(b) {
                        if npos > pos {
                            return None;
                        }
                    }
                    let nn = canon(&rep, *b);
                    tests.push(Test { pos, n: nn, e, r, ty: ity });
                }
                Op::Bin(..) | Op::CheckedBin { .. } => {
                    let (op, a, bb, checked) = binary(&i.op)?;
                    let known = consts.get(&bb).copied();
                    let (mut ca, mut cb) = (get(&cls, a), get(&cls, bb));
                    let grows = if checked || !i.ty.is_int() { None } else { linear::combine(op, ca, cb, known) };
                    if grows.is_none() {
                        ca = linear::as_lanes(&mut linear, a, ca);
                        cb = linear::as_lanes(&mut linear, bb, cb);
                    }
                    // A checked operation may only be a lane or the step of a sum.
                    let lanes = matches!((ca, cb), (Cls::Vec, Cls::Vec | Cls::Inv) | (Cls::Inv, Cls::Vec));
                    if checked && !lanes && !acc_back.contains_key(&d) {
                        return None;
                    }
                    match (op, ca, cb) {
                        (_, Cls::Inv, Cls::Inv) if !i.ty.is_vector() => {
                            cls.insert(d, Cls::Inv);
                        }
                        (BinOp::Add, Cls::Iv(c), Cls::Inv) | (BinOp::Add, Cls::Inv, Cls::Iv(c)) if i.ty == ity => {
                            let o = if matches!(ca, Cls::Iv(_)) { bb } else { a };
                            let Some(&k) = consts.get(&o) else {
                                if i.ty != FTy::U64 {
                                    cls.insert(d, grows?);
                                    continue;
                                }
                                // `p + i` on integers: the address of a byte
                                cls.insert(d, Cls::Addr(canon(&rep, o), c, 1));
                                continue;
                            };
                            c_lo = c_lo.min(c + k);
                            c_hi = c_hi.max(c + k);
                            cls.insert(d, Cls::Iv(c + k));
                        }
                        (BinOp::Sub, Cls::Iv(c), Cls::Inv) if i.ty == ity && known.is_some() => {
                            let k = known?;
                            c_lo = c_lo.min(c - k);
                            c_hi = c_hi.max(c - k);
                            cls.insert(d, Cls::Iv(c - k));
                        }
                        // `p + i * 8` on integers, turned into a pointer afterwards
                        (BinOp::Add, Cls::Inv, Cls::Idx(c, e)) if i.ty == FTy::U64 => {
                            cls.insert(d, Cls::Addr(canon(&rep, a), c, e));
                        }
                        (BinOp::Mul, Cls::Iv(c), Cls::Inv) if i.ty == FTy::U64 && known.is_some_and(|k| (1..=64).contains(&k)) => {
                            cls.insert(d, Cls::Idx(c, known? as u64));
                        }
                        (_, Cls::Acc, x) | (_, x, Cls::Acc) if acc_back.contains_key(&d) => {
                            if x != Cls::Vec {
                                return None;
                            }
                            let xv = if ca == Cls::Acc { bb } else { a };
                            let ai = acc_back[&d];
                            if accs[ai].ty != i.ty || accs[ai].op != op {
                                return None;
                            }
                            set_bits(i.ty, &mut ebits)?;
                            cls.insert(d, Cls::AccNext);
                            steps.push(Step::AccUpd { acc: ai, x: xv });
                            // After the sum: the value dies here, so SSE2 biases it in place
                            // instead of copying it first.
                            if checked {
                                steps.push(Step::Bounded { acc: ai, x: xv });
                            }
                        }
                        (_, Cls::Vec | Cls::Inv, Cls::Vec | Cls::Inv) => {
                            let lane = lane_op(op, i.ty, known)?;
                            set_bits(i.ty, &mut ebits)?;
                            cls.insert(d, Cls::Vec);
                            steps.push(Step::Bin { dst: d, op: lane, a: a, b: bb });
                            if checked {
                                let kind = Overflow::of(op, i.ty)?;
                                steps.push(Step::Overflow { kind, a: a, b: bb, r: d });
                            }
                        }
                        _ => {
                            cls.insert(d, grows?);
                        }
                    }
                }
                Op::Cast { src, from } => match get(&cls, *src) {
                    Cls::Iv(c) if *from == ity && ity.signed() && matches!(i.ty, FTy::I64 | FTy::U64) => {
                        cls.insert(d, Cls::Iv(c));
                    }
                    Cls::Iv(c) if *from == FTy::I64 && ity.signed() && i.ty == FTy::U64 => {
                        cls.insert(d, Cls::Iv(c));
                    }
                    addr @ Cls::Addr(..) if *from == FTy::U64 && i.ty == FTy::Ptr => {
                        cls.insert(d, addr);
                    }
                    Cls::Inv => {
                        cls.insert(d, Cls::Inv);
                    }
                    c => {
                        cls.insert(d, linear::cast(c, *from, i.ty)?);
                    }
                },
                Op::PtrAdd { base, off } => match (get(&cls, *base), get(&cls, *off)) {
                    (Cls::Inv, Cls::Idx(c, e)) => {
                        cls.insert(d, Cls::Addr(canon(&rep, *base), c, e));
                    }
                    (Cls::Inv, Cls::Iv(c)) if f.val_ty(*off) == FTy::U64 => {
                        cls.insert(d, Cls::Addr(canon(&rep, *base), c, 1));
                    }
                    (Cls::Inv, Cls::Inv) => {
                        cls.insert(d, Cls::Inv);
                    }
                    _ => return None,
                },
                Op::Load { addr } => match get(&cls, *addr) {
                    Cls::Addr(base, c, e) => {
                        set_bits(i.ty, &mut ebits)?;
                        if u64::from(elem_bits(i.ty)? / 8) != e {
                            return None;
                        }
                        let k = intern(&mut keys, Key { base, c, e });
                        cls.insert(d, Cls::Vec);
                        steps.push(Step::Load { dst: d, key: k });
                    }
                    Cls::Inv => {
                        let ca = canon(&rep, *addr);
                        match load_canon.get(&(ca, i.ty.bits(), i.ty.signed())) {
                            Some(&r) => {
                                rep.insert(d, r);
                            }
                            None => {
                                load_canon.insert((ca, i.ty.bits(), i.ty.signed()), d);
                                inv_loads.push(d);
                            }
                        }
                        cls.insert(d, Cls::Inv);
                    }
                    _ => return None,
                },
                _ => return None,
            }
        }
    }
    let ebits = ebits?;
    if tests.len() != ch.tests.len() || steps.is_empty() || store_keys.is_empty() && accs.is_empty() {
        return None;
    }
    for (ai, a) in accs.iter().enumerate() {
        if elem_bits(a.ty)? != ebits {
            return None;
        }
        if counts.get(&a.phi).copied().unwrap_or(0) != 1 {
            return None;
        }
        let upd = steps.iter().find_map(|st| match st {
            Step::AccUpd { acc, .. } if *acc == ai => Some(()),
            _ => None,
        });
        upd?;
    }
    for (&back, _) in acc_back.iter() {
        if counts.get(&back).copied().unwrap_or(0) != 0 {
            return None;
        }
    }
    for &(phi, _, _, back) in &phis {
        if let Some(Cls::Acc) = cls.get(&phi) {
            if cls.get(&back) != Some(&Cls::AccNext) {
                return None;
            }
        }
    }
    for k in 0..keys.len() {
        for j in 0..keys.len() {
            if k != j && keys[k].base == keys[j].base && (store_keys.contains(&k) || store_keys.contains(&j)) {
                return None;
            }
        }
    }
    let mut seen = HashSet::default();
    for t in &tests {
        let thr = s + t.e - if t.r { 1 } else { 0 };
        if thr < 0 || thr > (1 << 31) {
            return None;
        }
        seen.insert(t.pos);
    }
    for iv in &ivs {
        if !consts.contains_key(&iv.init) {
            return None;
        }
    }
    if ity.signed() {
        let e_max = tests.iter().map(|t| t.e).max()?;
        if c_hi > e_max + 1 || s + c_lo < ty_min || s > ty_max {
            return None;
        }
    }
    Some(Plan {
        h,
        p: ch.p,
        chain: ch.blocks,
        s,
        ivs,
        tests,
        accs,
        steps,
        keys,
        store_keys,
        linear,
        inv_loads,
        ebits,
        rep,
        defs,
        consts,
        cls,
        ity,
    })
}

fn intern(keys: &mut Vec<Key>, k: Key) -> usize {
    if let Some(i) = keys.iter().position(|x| *x == k) {
        return i;
    }
    keys.push(k);
    keys.len() - 1
}
