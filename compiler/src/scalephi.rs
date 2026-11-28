use crate::fir::{BinOp, BlockId, FTy, Func, Inst, Op, Term, Val};
use crate::fx::HashMap;

const SCALES: [i128; 4] = [1, 2, 4, 8];
const MAX_SITES: usize = 64;

struct Site {
    block: usize,
    phi_at: usize,
    phi: Val,
    index: Val,
    scale: Val,
    ty: FTy,
}

pub(crate) fn run(f: &mut Func) -> bool {
    if std::env::var_os("FIRN_NO_SCALEPHI").is_some() || f.constant_time || f.interrupt || !f.secret.is_empty() {
        return false;
    }
    if f.blocks.iter().enumerate().any(|(i, b)| b.id as usize != i) {
        return false;
    }
    let mut applied = 0;
    while applied < MAX_SITES {
        let Some(site) = find_site(f) else { break };
        apply(f, &site);
        applied += 1;
    }
    applied > 0
}

fn def_table(f: &Func) -> Vec<Option<(usize, usize)>> {
    let mut defs = vec![None; f.val_types.len()];
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, inst) in b.insts.iter().enumerate() {
            if let Some(slot) = inst.dst.and_then(|d| defs.get_mut(d as usize)) {
                *slot = Some((bi, ii));
            }
        }
    }
    defs
}

fn read_counts(f: &Func) -> (HashMap<Val, usize>, HashMap<Val, usize>) {
    let mut all: HashMap<Val, usize> = HashMap::default();
    let mut as_offset: HashMap<Val, usize> = HashMap::default();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for inst in &b.insts {
            buf.clear();
            inst.op.uses(&mut buf);
            for v in &buf {
                *all.entry(*v).or_insert(0) += 1;
            }
            if let Op::PtrAdd { off, .. } = &inst.op {
                *as_offset.entry(*off).or_insert(0) += 1;
            }
        }
        match &b.term {
            Term::BrCond { cond, .. } => *all.entry(*cond).or_insert(0) += 1,
            Term::Switch { val, .. } => *all.entry(*val).or_insert(0) += 1,
            Term::Ret(Some(v)) => *all.entry(*v).or_insert(0) += 1,
            _ => {}
        }
    }
    (all, as_offset)
}

fn scale_of(f: &Func, defs: &[Option<(usize, usize)>], v: Val) -> Option<i128> {
    let (b, i) = (*defs.get(v as usize)?)?;
    match f.blocks[b].insts[i].op {
        Op::Const(k) if SCALES.contains(&k) => Some(k),
        _ => None,
    }
}

fn scaled_operand(
    f: &Func,
    defs: &[Option<(usize, usize)>],
    v: Val,
    ty: FTy,
) -> Option<(Val, Val, i128)> {
    let (b, i) = (*defs.get(v as usize)?)?;
    let inst = &f.blocks[b].insts[i];
    match inst.op {
        Op::Bin(BinOp::Mul, x, c) if inst.ty == ty => Some((x, c, scale_of(f, defs, c)?)),
        _ => None,
    }
}

fn phi_incoming(f: &Func, block: usize) -> Vec<(usize, Val, Vec<(BlockId, Val)>, FTy)> {
    let mut out = Vec::new();
    for (ii, inst) in f.blocks[block].insts.iter().enumerate() {
        match (&inst.op, inst.dst) {
            (Op::Phi { incoming }, Some(d)) => out.push((ii, d, incoming.clone(), inst.ty)),
            _ => break,
        }
    }
    out
}

fn same_incoming(a: &[(BlockId, Val)], b: &[(BlockId, Val)]) -> bool {
    a.len() == b.len() && a.iter().all(|e| b.contains(e))
}

fn find_site(f: &Func) -> Option<Site> {
    let defs = def_table(f);
    let (reads, as_offset) = read_counts(f);
    let depth = crate::regalloc::loop_depth(f);
    for bi in 0..f.blocks.len() {
        let phis = phi_incoming(f, bi);
        for (phi_at, p, incoming, ty) in phis.iter() {
            if !matches!(ty, FTy::I64 | FTy::U64) {
                continue;
            }
            let p_reads = reads.get(p).copied().unwrap_or(0);
            if p_reads == 0 || as_offset.get(p).copied().unwrap_or(0) != p_reads {
                continue;
            }
            let mut scale: Option<(Val, i128)> = None;
            let mut indexes: Vec<(BlockId, Val)> = Vec::new();
            let mut ok = true;
            let mut def_depth = u32::MAX;
            for (pred, v) in incoming.iter() {
                let Some((x, c, k)) = scaled_operand(f, &defs, *v, *ty) else {
                    ok = false;
                    break;
                };
                let in_entry = matches!(defs[c as usize], Some((0, _)));
                if !in_entry || scale.map(|(c0, _)| c0 != c).unwrap_or(false) {
                    ok = false;
                    break;
                }
                scale = Some((c, k));
                let occurrences = incoming.iter().filter(|(_, w)| w == v).count();
                if reads.get(v).copied().unwrap_or(0) != occurrences + 1
                    || as_offset.get(v).copied().unwrap_or(0) != 1
                {
                    ok = false;
                    break;
                }
                if let Some((db, _)) = defs[*v as usize] {
                    def_depth = def_depth.min(depth.get(db).copied().unwrap_or(0));
                }
                indexes.push((*pred, x));
            }
            let Some((c, _)) = scale else { continue };
            if !ok {
                continue;
            }
            let Some((_, q, _, _)) = phis
                .iter()
                .find(|(_, q, inc, _)| q != p && same_incoming(inc, &indexes))
            else {
                continue;
            };
            if users_too_deep(f, *p, &depth, def_depth) {
                continue;
            }
            return Some(Site { block: bi, phi_at: *phi_at, phi: *p, index: *q, scale: c, ty: *ty });
        }
    }
    None
}

fn users_too_deep(f: &Func, p: Val, depth: &[u32], limit: u32) -> bool {
    for (bi, b) in f.blocks.iter().enumerate() {
        for inst in &b.insts {
            if matches!(inst.op, Op::PtrAdd { off, .. } if off == p) && depth.get(bi).copied().unwrap_or(0) > limit {
                return true;
            }
        }
    }
    false
}

fn apply(f: &mut Func, site: &Site) {
    f.blocks[site.block].insts.remove(site.phi_at);
    for bi in 0..f.blocks.len() {
        let mut ii = 0;
        while ii < f.blocks[bi].insts.len() {
            let hit = matches!(f.blocks[bi].insts[ii].op, Op::PtrAdd { off, .. } if off == site.phi);
            if hit {
                let scaled = f.new_val_pub(site.ty);
                let mul = Inst::new(Some(scaled), site.ty, Op::Bin(BinOp::Mul, site.index, site.scale));
                if let Op::PtrAdd { off, .. } = &mut f.blocks[bi].insts[ii].op {
                    *off = scaled;
                }
                f.blocks[bi].insts.insert(ii, mul);
                ii += 1;
            }
            ii += 1;
        }
    }
}
