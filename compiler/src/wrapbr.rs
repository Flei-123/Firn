// SPDX-License-Identifier: MPL-2.0
use crate::fir::{BinOp, Block, BlockId, CmpOp, FTy, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

const MAX_SITES: usize = 32;
const SIGN_SHIFT: i128 = 63;

type Defs = Vec<Option<(usize, usize)>>;

struct Tail {
    mul_at: usize,
    ptr_at: usize,
}

struct Lead {
    load_at: usize,
    mask_at: usize,
    and_at: usize,
    load: Inst,
}

struct Site {
    block: usize,
    add_at: usize,
    sign: Val,
    chain: Vec<Inst>,
    tail: Option<Tail>,
    lead: Option<Lead>,
    check_at: Option<usize>,
}

fn checked_form_enabled() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FIRN_NO_WRAPBR_CHECKED").is_none())
}

pub(crate) fn run(f: &mut Func) -> bool {
    if std::env::var_os("FIRN_NO_WRAPBR").is_some() || f.constant_time || f.interrupt || !f.secret.is_empty() {
        return false;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return false;
    }
    let mut order: Vec<BlockId> = (0..f.blocks.len() as BlockId).collect();
    let mut cold: HashSet<BlockId> = HashSet::default();
    let mut applied = 0;
    while applied < MAX_SITES {
        let site = match find_site(f, &cold) {
            Some(s) => s,
            None => break,
        };
        apply(f, &site, &mut order, &mut cold);
        applied += 1;
    }
    if applied == 0 {
        return false;
    }
    crate::inline::apply_block_order(f, &order);
    true
}

fn def_table(f: &Func) -> Defs {
    let mut defs: Defs = vec![None; f.val_types.len()];
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            if let Some(slot) = inst.dst.and_then(|d| defs.get_mut(d as usize)) {
                *slot = Some((bi, ii));
            }
        }
    }
    defs
}

fn def_inst<'a>(f: &'a Func, defs: &Defs, v: Val) -> Option<&'a Inst> {
    let (b, i) = (*defs.get(v as usize)?)?;
    Some(&f.blocks[b].insts[i])
}

fn uses_val(op: &Op, v: Val) -> bool {
    let mut buf = Vec::new();
    op.uses(&mut buf);
    buf.contains(&v)
}

fn predecessors(f: &Func) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); f.blocks.len()];
    for (bi, b) in f.blocks.iter().enumerate() {
        b.term.for_each_succ(|s| preds[s as usize].push(bi));
    }
    preds
}

fn under_sign_test(f: &Func, defs: &Defs, preds: &[usize], bi: usize, sign: Val) -> bool {
    preds.iter().any(|&p| match &f.blocks[p].term {
        Term::BrCond { cond, then_bb, .. } if *then_bb as usize == bi => match def_inst(f, defs, *cond).map(|i| &i.op) {
            Some(Op::Cmp { op: CmpOp::Lt, a, .. }) => *a == sign,
            Some(Op::Cmp { op: CmpOp::Ge, ty: FTy::U64, a, .. }) => *a == sign,
            _ => false,
        },
        _ => false,
    })
}

fn find_site(f: &Func, cold: &HashSet<BlockId>) -> Option<Site> {
    let in_loop = crate::inline::loop_blocks(f);
    let uses = crate::usecount::counts(f);
    let defs = def_table(f);
    let preds = predecessors(f);
    for (bi, b) in f.blocks.iter().enumerate() {
        if !in_loop[bi] || cold.contains(&b.id) {
            continue;
        }
        for k in 0..b.insts.len() {
            let site = match match_site(f, &defs, &uses, bi, k) {
                Some(s) => s,
                None => continue,
            };
            if !under_sign_test(f, &defs, &preds[bi], bi, site.sign) {
                return Some(site);
            }
        }
    }
    None
}

fn is_sign_shift(f: &Func, defs: &Defs, mask: Val, sign: Val) -> bool {
    let inst = match def_inst(f, defs, mask) {
        Some(i) => i,
        None => return false,
    };
    match &inst.op {
        Op::Bin(BinOp::Shr, x, amount) if *x == sign && inst.ty == FTy::I64 => {
            matches!(def_inst(f, defs, *amount).map(|i| &i.op), Some(Op::Const(SIGN_SHIFT)))
        }
        _ => false,
    }
}

fn match_site(f: &Func, defs: &Defs, uses: &[u32], bi: usize, k: usize) -> Option<Site> {
    let add = &f.blocks[bi].insts[k];
    let (sum, sign, masked) = match (&add.op, add.dst) {
        (Op::Bin(BinOp::Add, a, b), Some(d)) if matches!(add.ty, FTy::U64 | FTy::I64) => (d, *a, *b),
        _ => return None,
    };
    if f.val_ty(sign) != FTy::I64 || f.is_secret(sign) {
        return None;
    }
    let and = def_inst(f, defs, masked)?;
    let (mask, len) = match &and.op {
        Op::Bin(BinOp::And, a, b) if is_sign_shift(f, defs, *b, sign) => (*b, *a),
        Op::Bin(BinOp::And, a, b) if is_sign_shift(f, defs, *a, sign) => (*a, *b),
        _ => return None,
    };
    let mut chain = vec![def_inst(f, defs, mask)?.clone(), and.clone(), add.clone()];
    let tail = find_tail(f, uses, bi, k, sum).map(|(t, extra)| {
        chain.extend(extra);
        t
    });
    let lead = find_lead(f, defs, uses, bi, k, [masked, mask, len]);
    let check_at = find_check(f, uses, bi, k, sum, len);
    Some(Site { block: bi, add_at: k, sign, chain, tail, lead, check_at })
}

fn find_check(f: &Func, uses: &[u32], bi: usize, k: usize, sum: Val, len: Val) -> Option<usize> {
    if !checked_form_enabled() || uses.get(sum as usize).copied() != Some(1) {
        return None;
    }
    let next = f.blocks[bi].insts.get(k + 1)?;
    match (&next.op, next.dst) {
        (Op::CheckedIdxV { idx, len: checked_len, .. }, Some(_)) if *idx == sum && *checked_len == len => Some(k + 1),
        _ => None,
    }
}

fn find_lead(f: &Func, defs: &Defs, uses: &[u32], bi: usize, k: usize, vals: [Val; 3]) -> Option<Lead> {
    let [masked, mask, len] = vals;
    let mut at = [0usize; 3];
    for (slot, v) in at.iter_mut().zip(vals) {
        let (b, i) = (*defs.get(v as usize)?)?;
        if b != bi || i >= k || uses.get(v as usize).copied() != Some(1) {
            return None;
        }
        *slot = i;
    }
    let [and_at, mask_at, load_at] = at;
    let insts = &f.blocks[bi].insts;
    if !matches!(insts[load_at].op, Op::Load { .. }) || insts[load_at + 1..k].iter().any(|i| crate::opt::writes_memory(&i.op)) {
        return None;
    }
    Some(Lead { load_at, mask_at, and_at, load: insts[load_at].clone() })
}

fn find_tail(f: &Func, uses: &[u32], bi: usize, k: usize, sum: Val) -> Option<(Tail, Vec<Inst>)> {
    if uses.get(sum as usize).copied() != Some(1) {
        return None;
    }
    let insts = &f.blocks[bi].insts;
    let mul_at = (k + 1..insts.len()).find(|&i| uses_val(&insts[i].op, sum))?;
    let (product, scale) = match (&insts[mul_at].op, insts[mul_at].dst) {
        (Op::Bin(BinOp::Mul, a, b), Some(x)) if *a == sum && *b != sum => (x, *b),
        (Op::Bin(BinOp::Mul, a, b), Some(x)) if *b == sum && *a != sum => (x, *a),
        _ => return None,
    };
    if uses.get(product as usize).copied() != Some(1) {
        return None;
    }
    let ptr_at = (mul_at + 1..insts.len()).find(|&i| uses_val(&insts[i].op, product))?;
    let base = match &insts[ptr_at].op {
        Op::PtrAdd { base, off } if *off == product => *base,
        _ => return None,
    };
    let redefined = insts[k + 1..=ptr_at].iter().any(|i| i.dst == Some(base) || i.dst == Some(scale));
    if redefined {
        return None;
    }
    Some((Tail { mul_at, ptr_at }, vec![insts[mul_at].clone(), insts[ptr_at].clone()]))
}

fn clone_chain(f: &mut Func, chain: &[Inst], map: &mut HashMap<Val, Val>) -> Vec<Inst> {
    let mut out = Vec::with_capacity(chain.len());
    for inst in chain {
        let mut copy = inst.clone();
        copy.op.for_each_use_mut(|v| {
            if let Some(n) = map.get(v) {
                *v = *n;
            }
        });
        if let Some(d) = inst.dst {
            let nv = f.new_val_pub(f.val_ty(d));
            map.insert(d, nv);
            copy.dst = Some(nv);
        }
        out.push(copy);
    }
    out
}

fn retarget_phis(f: &mut Func, succs: &[BlockId], from: BlockId, to: BlockId) {
    for &s in succs {
        let block = &mut f.blocks[s as usize];
        let n = block.phi_count();
        for inst in block.insts[..n].iter_mut() {
            if let Op::Phi { incoming } = &mut inst.op {
                for edge in incoming.iter_mut().filter(|e| e.0 == from) {
                    edge.0 = to;
                }
            }
        }
    }
}

struct Split {
    bid: BlockId,
    head: Vec<Inst>,
    cond: Val,
    cont_insts: Vec<Inst>,
    cold_insts: Vec<Inst>,
    term: Term,
}

fn fresh_ids(f: &Func) -> (BlockId, BlockId) {
    let cont_id = f.blocks.len() as BlockId;
    (cont_id, cont_id + 1)
}

fn split(f: &mut Func, parts: Split, order: &mut Vec<BlockId>, cold: &mut HashSet<BlockId>) {
    let Split { bid, head, cond, cont_insts, cold_insts, term } = parts;
    let (cont_id, cold_id) = fresh_ids(f);
    let succs = term.successors();
    f.blocks[bid as usize] = Block { id: bid, insts: head, term: Term::BrCond { cond, then_bb: cold_id, else_bb: cont_id } };
    f.blocks.push(Block { id: cont_id, insts: cont_insts, term });
    f.blocks.push(Block { id: cold_id, insts: cold_insts, term: Term::Br(cont_id) });
    retarget_phis(f, &succs, bid, cont_id);
    let at = order.iter().position(|&b| b == bid).unwrap_or(order.len() - 1);
    order.insert(at + 1, cont_id);
    order.push(cold_id);
    cold.insert(cold_id);
}

fn apply_checked(f: &mut Func, site: &Site, check_at: usize, order: &mut Vec<BlockId>, cold: &mut HashSet<BlockId>) {
    let bid = site.block as BlockId;
    let old = std::mem::take(&mut f.blocks[site.block].insts);
    let term = f.blocks[site.block].term.clone();
    let check = old[check_at].clone();
    let result = check.dst.expect("wrapbr check result");
    let len = match &check.op {
        Op::CheckedIdxV { len, .. } => *len,
        _ => unreachable!("wrapbr check site"),
    };
    let mut chain = site.chain.clone();
    chain.push(check.clone());
    let mut map: HashMap<Val, Val> = HashMap::default();
    let cold_insts = clone_chain(f, &chain, &mut map);
    let mut head: Vec<Inst> = old[..site.add_at].to_vec();
    let out_of_range = f.new_val_pub(FTy::Bool);
    let compare = Op::Cmp { op: CmpOp::Ge, ty: FTy::U64, a: site.sign, b: len };
    head.push(Inst::like(Some(out_of_range), FTy::Bool, compare, check.loc));
    let (_, cold_id) = fresh_ids(f);
    let incoming = vec![(bid, site.sign), (cold_id, map[&result])];
    let mut cont_insts = vec![Inst::like(Some(result), check.ty, Op::Phi { incoming }, check.loc)];
    cont_insts.extend(old.into_iter().skip(check_at + 1));
    let parts = Split { bid, head, cond: out_of_range, cont_insts, cold_insts, term };
    split(f, parts, order, cold);
}

fn apply(f: &mut Func, site: &Site, order: &mut Vec<BlockId>, cold: &mut HashSet<BlockId>) {
    if let Some(check_at) = site.check_at {
        return apply_checked(f, site, check_at, order, cold);
    }
    let bi = site.block;
    let bid = bi as BlockId;
    let old = std::mem::take(&mut f.blocks[bi].insts);
    let term = f.blocks[bi].term.clone();
    let (result_at, removed) = match &site.tail {
        Some(t) => (t.ptr_at, vec![site.add_at, t.mul_at, t.ptr_at]),
        None => (site.add_at, vec![site.add_at]),
    };
    let result = old[result_at].dst.expect("wrapbr result");
    let (result_ty, loc) = (old[result_at].ty, old[result_at].loc);
    let sum = old[site.add_at].dst.expect("wrapbr sum");
    let mut head: Vec<Inst> = old[..site.add_at]
        .iter()
        .enumerate()
        .filter(|(i, _)| site.lead.as_ref().map_or(true, |l| ![l.load_at, l.mask_at, l.and_at].contains(i)))
        .map(|(_, inst)| inst.clone())
        .collect();
    let hot = if site.tail.is_some() {
        let mut hot_map: HashMap<Val, Val> = HashMap::default();
        hot_map.insert(sum, site.sign);
        head.extend(clone_chain(f, &site.chain[3..], &mut hot_map));
        hot_map[&result]
    } else {
        site.sign
    };
    let mut cold_map: HashMap<Val, Val> = HashMap::default();
    let mut cold_chain: Vec<Inst> = site.lead.iter().map(|l| l.load.clone()).collect();
    cold_chain.extend(site.chain.iter().cloned());
    let cold_insts = clone_chain(f, &cold_chain, &mut cold_map);
    let zero = f.new_val_pub(FTy::I64);
    head.push(Inst::like(Some(zero), FTy::I64, Op::Const(0), loc));
    let negative = f.new_val_pub(FTy::Bool);
    head.push(Inst::like(
        Some(negative),
        FTy::Bool,
        Op::Cmp { op: CmpOp::Lt, ty: FTy::I64, a: site.sign, b: zero },
        loc,
    ));
    let (_, cold_id) = fresh_ids(f);
    let phi = Inst::like(
        Some(result),
        result_ty,
        Op::Phi { incoming: vec![(bid, hot), (cold_id, cold_map[&result])] },
        loc,
    );
    let mut cont_insts = vec![phi];
    cont_insts.extend(
        old.into_iter()
            .enumerate()
            .filter(|(i, _)| *i > site.add_at && !removed.contains(i))
            .map(|(_, inst)| inst),
    );
    split(f, Split { bid, head, cond: negative, cont_insts, cold_insts, term }, order, cold);
}
