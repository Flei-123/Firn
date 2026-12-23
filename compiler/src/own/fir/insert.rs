use super::live::{Free, Handle};
use super::slots::Slots;
use crate::fir::{FTy, Func, Inst, Op, Val};
use crate::fx::{HashMap, HashSet};

fn cell_load(f: &mut Func, sl: &Slots, cell: usize, out: &mut Vec<Inst>) -> Val {
    let (s, off) = sl.cells[cell];
    let mut addr = sl.base[s];
    if off != 0 {
        let c = f.new_val_pub(FTy::I64);
        out.push(Inst::new(Some(c), FTy::I64, Op::Const(off as i128)));
        let p = f.new_val_pub(FTy::Ptr);
        out.push(Inst::new(Some(p), FTy::Ptr, Op::PtrAdd { base: addr, off: c }));
        addr = p;
    }
    let h = f.new_val_pub(FTy::I64);
    out.push(Inst::new(Some(h), FTy::I64, Op::Load { addr }));
    h
}

/// Inserts the frees inside blocks. The ones in `reuse` stay out, their handles
/// are returned for the reuse step.
pub(crate) fn apply(f: &mut Func, sl: &Slots, frees: &[Free], drop_fns: &[String], reuse: &HashSet<usize>) -> (usize, HashMap<usize, Val>) {
    let mut order: Vec<(usize, &Free)> = frees.iter().enumerate().filter(|(_, fr)| fr.from.is_none()).collect();
    order.sort_by(|a, b| (b.1.block, b.1.pos).cmp(&(a.1.block, a.1.pos)));
    let mut handles: HashMap<usize, Val> = HashMap::default();
    let mut n = 0;
    for (i, fr) in order {
        let mut seq = Vec::new();
        let h = load_handle(f, sl, fr, &mut seq);
        if reuse.contains(&i) {
            handles.insert(i, h);
        } else {
            seq.push(drop_call(&drop_fns[fr.site], h));
            n += 1;
        }
        let insts = &mut f.blocks[fr.block].insts;
        let at = fr.pos.min(insts.len());
        insts.splice(at..at, seq);
    }
    (n, handles)
}

/// Inserts the frees on edges. Has to run after the reuse step, which works
/// with the block numbers and paths of the analysis.
pub(crate) fn apply_on_edges(f: &mut Func, sl: &Slots, frees: &[Free], drop_fns: &[String]) -> usize {
    let mut split: HashMap<(usize, usize), usize> = HashMap::default();
    let mut n = 0;
    for fr in frees {
        let Some(from) = fr.from else { continue };
        let known = split.get(&(from, fr.block)).copied();
        if known.is_none() && !branches_to(f, from, fr.block) {
            continue;
        }
        let z = known.unwrap_or_else(|| crate::promote::split_edge(f, from, fr.block));
        split.insert((from, fr.block), z);
        let mut seq = Vec::new();
        let h = load_handle(f, sl, fr, &mut seq);
        seq.push(drop_call(&drop_fns[fr.site], h));
        f.blocks[z].insts.extend(seq);
        n += 1;
    }
    n
}

fn branches_to(f: &Func, from: usize, to: usize) -> bool {
    let id = f.blocks[to].id;
    let mut found = false;
    f.blocks[from].term.for_each_succ(|s| found |= s == id);
    found
}

fn load_handle(f: &mut Func, sl: &Slots, fr: &Free, seq: &mut Vec<Inst>) -> Val {
    match fr.handle {
        Handle::Val(v) => v,
        Handle::Cell(c) => cell_load(f, sl, c, seq),
    }
}

fn drop_call(name: &str, h: Val) -> Inst {
    Inst::new(None, FTy::Void, Op::Call { name: name.to_string(), args: vec![h] })
}
