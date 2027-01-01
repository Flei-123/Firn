// SPDX-License-Identifier: MPL-2.0
use super::int_registers::fits;
use super::*;
use crate::fir::Term;

const WIDE: i128 = 0x0123_4567_89AB_CDEF;

#[test]
fn only_single_write_wide_constants_are_cheap_to_spill() {
    let mut f = Func::new("t", vec![], FTy::U64);
    let wide = f.push(0, FTy::U64, Op::Const(WIDE));
    let narrow = f.push(0, FTy::U64, Op::Const(7));
    let rewritten = f.push(0, FTy::U64, Op::Const(WIDE));
    f.blocks[0].insts.push(crate::fir::Inst::like(Some(rewritten), FTy::U64, Op::Copy { src: wide }, Default::default()));
    f.set_term(0, Term::Ret(Some(narrow)));
    let found = wide_constants(&f, &immediate_consts(&f));
    assert!(found.contains(&wide));
    assert!(!found.contains(&narrow), "an immediate needs no place at all");
    assert!(!found.contains(&rewritten), "a value written twice is not a constant");
}

fn interval(val: Val, weight: u64, killed: RegMask) -> Iv {
    Iv { val, start: 0, end: 10, weight, killed, is_cell: false }
}

#[test]
fn an_unplaced_value_takes_a_register_that_is_free_over_its_pieces() {
    let f = Func::new("t", vec![FTy::U64, FTy::U64, FTy::U64], FTy::U64);
    let mut scan = Scan::new(&f, all_on_the_stack(&f));
    scan.segs = vec![vec![(0, 4)], vec![(6, 10)], vec![(0, 10)]];
    let pref = ["r8", "r9"];
    scan.assign.insert(0, "r8");
    let ivs = [interval(0, 5, 0), interval(1, 5, 0), interval(2, 50, 0)];
    scan.retry_unplaced(&ivs, &pref);
    // The heaviest goes first and takes the only register that is free all along.
    assert_eq!(scan.assign.get(&2), Some(&"r9"));
    assert_eq!(scan.assign.get(&1), Some(&"r8"), "the gap behind value 0 is usable");
    assert!(ivs.iter().all(|iv| fits(iv, scan.assign[&iv.val])));
}

#[test]
fn a_second_look_respects_the_clobbered_registers() {
    let f = Func::new("t", vec![FTy::U64], FTy::U64);
    let mut scan = Scan::new(&f, all_on_the_stack(&f));
    scan.segs = vec![vec![(0, 10)]];
    scan.retry_unplaced(&[interval(0, 5, reg_bit("r8"))], &["r8"]);
    assert!(scan.assign.is_empty());
}
