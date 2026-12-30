// SPDX-License-Identifier: MPL-2.0
//! `base + x * F` computed once and used by several accesses goes back into every access.
//!
//! After `cse` a scaled index is one value: `keys[i]` in one block and `counts[i]` in the next
//! share `i * 8`, and a load and a store share the whole address. x86 computes
//! `[base + i*8]` in the operand for free, but the code generator folds it only into the access
//! right behind it. So every access gets its own copy of the scale and the sum, and the shared
//! ones die, together with the registers they held across blocks.
//!
//! Done only when EVERY reader of the product is such an address (otherwise it stays anyway), and
//! never into a deeper loop: there a hoisted address is worth its register. Except for several
//! `static` arrays behind one index: `[symbol + i*F]` needs no base register, so the index alone
//! replaces all their hoisted addresses.
//! Runs on SSA, so a copy reads the same operands as the original wherever that dominates.
//! `FIRN_NO_ADDRCOPY=1` switches it off.

use crate::chainsink::scaled_index;
use crate::fir::{BinOp, Func, Inst, Op, Term, Val};
use crate::fx::{HashMap, HashSet};

type Place = (usize, usize);

struct Uses {
    at: HashMap<Val, Vec<Place>>,
    by_terminator: Vec<Val>,
}

/// One access: where it is, the sum it reads and the product inside that sum. The two
/// instructions are copies, because insertions move the places of the originals.
struct Access {
    place: Place,
    sum: Inst,
    product: Inst,
}

fn collect_uses(f: &Func) -> Uses {
    let mut uses = Uses { at: HashMap::default(), by_terminator: Vec::new() };
    let mut buf = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            buf.clear();
            i.op.uses(&mut buf);
            for v in &buf {
                uses.at.entry(*v).or_default().push((bi, ii));
            }
        }
        if let Term::Ret(Some(v)) | Term::BrCond { cond: v, .. } | Term::Switch { val: v, .. } = &b.term {
            uses.by_terminator.push(*v);
        }
    }
    uses
}

fn inst(f: &Func, p: Place) -> &Inst {
    &f.blocks[p.0].insts[p.1]
}

/// Is `sum` a full-width address with `product` as its index part?
fn adds_product(i: &Inst, product: Val) -> bool {
    match &i.op {
        Op::PtrAdd { base, off } => *off == product && *base != product,
        Op::Bin(BinOp::Add, x, y) => i.ty.bits() == 64 && *y == product && *x != product,
        _ => false,
    }
}

fn accesses_through(op: &Op, sum: Val) -> bool {
    match op {
        Op::Load { addr } => *addr == sum,
        Op::Store { addr, val } => *addr == sum && *val != sum,
        _ => false,
    }
}

/// The values that are the address of a `static` and can be named in a memory operand.
fn symbol_addresses(f: &Func) -> HashSet<Val> {
    let indexed_symbols =
        crate::target::x86_64_machine() && !crate::target::windows() && !crate::target::pic();
    let insts = f.blocks.iter().flat_map(|b| b.insts.iter()).filter(|_| indexed_symbols);
    insts.filter(|i| matches!(i.op, Op::GlobalAddr { .. })).filter_map(|i| i.dst).collect()
}

fn based_on(sum: &Inst, bases: &HashSet<Val>) -> bool {
    match &sum.op {
        Op::PtrAdd { base: x, .. } | Op::Bin(_, x, _) => bases.contains(x),
        _ => false,
    }
}

/// Every access behind the product at `at`, or nothing if anything else reads it.
fn accesses(f: &Func, uses: &Uses, depth: &[u32], symbols: &HashSet<Val>, at: Place) -> Option<Vec<Access>> {
    let product = inst(f, at).dst?;
    let mut found = Vec::new();
    let (mut sums, mut deeper) = (0, false);
    for &sum_at in uses.at.get(&product)? {
        let sum = inst(f, sum_at);
        let d = sum.dst.filter(|_| adds_product(sum, product))?;
        if uses.by_terminator.contains(&d) {
            return None;
        }
        sums += 1;
        for &place in uses.at.get(&d)? {
            if !accesses_through(&inst(f, place).op, d) {
                return None;
            }
            if depth[place.0] > depth[at.0] {
                if !based_on(sum, symbols) {
                    return None;
                }
                deeper = true;
            }
            found.push(Access { place, sum: sum.clone(), product: inst(f, at).clone() });
        }
    }
    // One hoisted address costs no more than the index register that would replace it.
    let worth_it = !deeper || sums > 1;
    (worth_it && found.len() > 1 && !uses.by_terminator.contains(&product)).then_some(found)
}

fn find(f: &Func) -> Vec<Access> {
    let mut consts: HashMap<Val, i128> = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| b.insts.iter()) {
        if let (Some(d), Op::Const(k)) = (i.dst, &i.op) {
            consts.insert(d, *k);
        }
    }
    let scaled = |i: &Inst| i.ty.bits() == 64 && scaled_index(&i.op, &consts).is_some();
    if !f.blocks.iter().any(|b| b.insts.iter().any(scaled)) {
        return Vec::new();
    }
    let (uses, depth) = (collect_uses(f), crate::regalloc::loop_depth(f));
    let symbols = symbol_addresses(f);
    let mut all = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, _) in b.insts.iter().enumerate().filter(|(_, i)| scaled(i)) {
            all.extend(accesses(f, &uses, &depth, &symbols, (bi, ii)).into_iter().flatten());
        }
    }
    all
}

/// Puts copies of the product and the sum in front of the access and lets it read them.
fn copy_address(f: &mut Func, a: Access) {
    let Access { place, mut sum, mut product } = a;
    let (old_product, old_sum) = (product.dst, sum.dst);
    let (new_product, new_sum) = (f.new_val_pub(product.ty), f.new_val_pub(sum.ty));
    product.dst = Some(new_product);
    sum.dst = Some(new_sum);
    sum.op.for_each_use_mut(|v| {
        if Some(*v) == old_product {
            *v = new_product;
        }
    });
    let insts = &mut f.blocks[place.0].insts;
    insts[place.1].op.for_each_use_mut(|v| {
        if Some(*v) == old_sum {
            *v = new_sum;
        }
    });
    let loc = insts[place.1].loc;
    product.loc = loc;
    sum.loc = loc;
    insts.splice(place.1..place.1, [product, sum]);
}

/// The caller removes the dead originals.
pub(crate) fn run(f: &mut Func) -> bool {
    if std::env::var_os("FIRN_NO_ADDRCOPY").is_some() || f.constant_time || !f.secret.is_empty() {
        return false;
    }
    let mut found = find(f);
    // From the back: an insertion moves only what stands behind it.
    found.sort_by(|x, y| y.place.cmp(&x.place));
    let changed = !found.is_empty();
    for a in found {
        copy_address(f, a);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::FTy;

    /// `keys[i]` in block 0, `counts[i] = keys[i]` in block 1.
    fn two_blocks() -> (Func, Val) {
        let mut f = Func::new("t", vec![FTy::Ptr, FTy::Ptr, FTy::U64], FTy::Void);
        let next = f.add_block();
        let eight = f.push(0, FTy::U64, Op::Const(8));
        let product = f.push(0, FTy::U64, Op::Bin(BinOp::Mul, 2, eight));
        let key = f.push(0, FTy::Ptr, Op::PtrAdd { base: 0, off: product });
        let loaded = f.push(0, FTy::U64, Op::Load { addr: key });
        f.set_term(0, Term::Br(next));
        let count = f.push(next, FTy::Ptr, Op::PtrAdd { base: 1, off: product });
        let slot = f.push(next, FTy::U64, Op::Load { addr: count });
        f.push(next, FTy::U64, Op::Bin(BinOp::Add, loaded, slot));
        f.set_term(next, Term::Ret(None));
        (f, product)
    }

    #[test]
    fn every_access_gets_its_own_address() {
        let (mut f, product) = two_blocks();
        assert!(run(&mut f));
        for b in &f.blocks {
            let load = b.insts.iter().position(|i| matches!(i.op, Op::Load { .. })).unwrap();
            assert!(adds_product(&b.insts[load - 1], b.insts[load - 2].dst.unwrap()));
        }
        let readers = collect_uses(&f).at.get(&product).map_or(0, |r| r.len());
        assert_eq!(readers, 2, "only the two dead sums still read the shared product");
    }

    /// The product of block 0 is copied into block 1 after block 1 itself has grown.
    #[test]
    fn copies_take_the_right_instruction_after_insertions() {
        let (mut f, _) = two_blocks();
        let eight = f.push(1, FTy::U64, Op::Const(8));
        let second = f.push(1, FTy::U64, Op::Bin(BinOp::Mul, eight, eight));
        let last = f.add_block();
        f.set_term(1, Term::Br(last));
        for _ in 0..2 {
            let p = f.push(last, FTy::Ptr, Op::PtrAdd { base: 0, off: second });
            f.push(last, FTy::U64, Op::Load { addr: p });
        }
        f.set_term(last, Term::Ret(None));
        assert!(run(&mut f));
        for b in &f.blocks {
            for (ii, i) in b.insts.iter().enumerate().filter(|(_, i)| matches!(i.op, Op::Load { .. })) {
                assert!(accesses_through(&i.op, b.insts[ii - 1].dst.unwrap()));
                assert!(adds_product(&b.insts[ii - 1], b.insts[ii - 2].dst.unwrap()));
            }
        }
    }

    #[test]
    fn a_product_with_another_reader_stays() {
        let (mut f, product) = two_blocks();
        f.push(1, FTy::U64, Op::Bin(BinOp::Add, product, product));
        assert!(!run(&mut f));
    }
}
