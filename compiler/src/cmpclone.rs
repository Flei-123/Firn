//! A comparison that only steers branches is repeated in front of each of them: `cmp` + `jcc` is
//! cheaper than keeping the boolean alive (`sete`, `movzx`, `test`, `jnz`). `cse` had merged the
//! two, so this runs behind every pass that could merge them again. `FIRN_NO_CMPCLONE=1`
//! switches it off.

use crate::fir::{Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

struct Compare {
    block: usize,
    inst: Inst,
}

fn integer_compares(f: &Func) -> HashMap<Val, Compare> {
    let mut found = HashMap::default();
    for (block, b) in f.blocks.iter().enumerate() {
        for i in &b.insts {
            if let (Some(d), Op::Cmp { ty, .. }) = (i.dst, &i.op) {
                if !ty.is_float() {
                    found.insert(d, Compare { block, inst: i.clone() });
                }
            }
        }
    }
    found
}

/// The values something other than a conditional branch reads.
fn read_as_values(f: &Func) -> HashSet<Val> {
    let mut read = HashSet::default();
    let mut buf = Vec::new();
    for b in &f.blocks {
        for i in &b.insts {
            buf.clear();
            i.op.uses(&mut buf);
            read.extend(buf.iter().copied());
        }
        if let Term::Ret(Some(v)) | Term::Switch { val: v, .. } = &b.term {
            read.insert(*v);
        }
    }
    read
}

/// Per comparison the blocks whose branch reads it.
fn branches(f: &Func) -> HashMap<Val, Vec<usize>> {
    let mut at: HashMap<Val, Vec<usize>> = HashMap::default();
    for (block, b) in f.blocks.iter().enumerate() {
        if let Term::BrCond { cond, .. } = &b.term {
            at.entry(*cond).or_default().push(block);
        }
    }
    at
}

fn worth_repeating(f: &Func, depth: &[u32], cmp: &Compare, users: &[usize]) -> bool {
    let already_fused = users == [cmp.block]
        && f.blocks[cmp.block].insts.last().is_some_and(|i| i.dst == cmp.inst.dst);
    // In a deeper loop the hoisted boolean is as cheap as the comparison and needs one register.
    // The operands still hold there: in SSA nothing redefines them behind a dominating compare.
    !already_fused && users.iter().all(|&u| depth[u] <= depth[cmp.block])
}

fn repeat(f: &mut Func, block: usize, cmp: &Compare) {
    let copy = f.new_val_pub(cmp.inst.ty);
    f.blocks[block].insts.push(Inst::like(Some(copy), cmp.inst.ty, cmp.inst.op.clone(), cmp.inst.loc));
    if let Term::BrCond { cond, .. } = &mut f.blocks[block].term {
        *cond = copy;
    }
}

/// The caller removes the dead originals.
pub(crate) fn run(f: &mut Func) -> usize {
    if std::env::var_os("FIRN_NO_CMPCLONE").is_some() || f.constant_time || !f.secret.is_empty() {
        return 0;
    }
    let compares = integer_compares(f);
    if compares.is_empty() {
        return 0;
    }
    let (read, users) = (read_as_values(f), branches(f));
    let depth = crate::regalloc::loop_depth(f);
    let mut repeated: Vec<(usize, Val)> = users
        .iter()
        .filter(|(v, _)| !read.contains(v))
        .filter_map(|(v, at)| compares.get(v).map(|c| (*v, c, at)))
        .filter(|(_, c, at)| worth_repeating(f, &depth, c, at))
        .flat_map(|(v, _, at)| at.iter().map(move |&b| (b, v)))
        .collect();
    // Map order is not stable, and the new value numbers must be.
    repeated.sort_unstable();
    for &(block, v) in &repeated {
        repeat(f, block, &compares[&v]);
    }
    repeated.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{CmpOp, FTy};

    fn two_branches_on_one_compare() -> (Func, Val) {
        let mut f = Func::new("t", vec![FTy::U64, FTy::U64], FTy::Void);
        let (second, end) = (f.add_block(), f.add_block());
        let eq = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Eq, ty: FTy::U64, a: 0, b: 1 });
        f.set_term(0, Term::BrCond { cond: eq, then_bb: second as u32, else_bb: end as u32 });
        f.set_term(second, Term::BrCond { cond: eq, then_bb: end as u32, else_bb: end as u32 });
        f.set_term(end, Term::Ret(None));
        (f, eq)
    }

    #[test]
    fn every_branch_compares_for_itself() {
        let (mut f, eq) = two_branches_on_one_compare();
        assert_eq!(run(&mut f), 2);
        for b in &f.blocks[..2] {
            let Term::BrCond { cond, .. } = b.term else { panic!("branch expected") };
            assert_ne!(cond, eq);
            assert_eq!(b.insts.last().and_then(|i| i.dst), Some(cond));
        }
    }

    #[test]
    fn a_boolean_that_is_read_stays() {
        let (mut f, eq) = two_branches_on_one_compare();
        f.push(1, FTy::Bool, Op::Copy { src: eq });
        assert_eq!(run(&mut f), 0);
    }
}
