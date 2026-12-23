// SPDX-License-Identifier: MPL-2.0
//! Is a comparison already decided by other comparisons of the same operands?
//!
//! `while i < n { if i >= n { .. } }` asks the same question twice, only
//! spelled differently. A comparison of `a` and `b` is the set of relations it
//! accepts, out of {less, equal, greater}; what the branches on the way into a
//! block leave over is the intersection of such sets.

use crate::fir::{CmpOp, FTy, Func, Op, Val};
use crate::fx::HashMap;

const LESS: u8 = 1;
const EQUAL: u8 = 2;
const GREATER: u8 = 4;
const ANY: u8 = LESS | EQUAL | GREATER;

pub(crate) struct Comparisons {
    by_result: HashMap<Val, (CmpOp, FTy, Val, Val)>,
    same_const: HashMap<Val, Val>,
}

fn accepted(op: CmpOp) -> u8 {
    match op {
        CmpOp::Lt => LESS,
        CmpOp::Le => LESS | EQUAL,
        CmpOp::Gt => GREATER,
        CmpOp::Ge => GREATER | EQUAL,
        CmpOp::Eq => EQUAL,
        CmpOp::Ne => LESS | GREATER,
    }
}

/// The relation of `b` to `a`, given the relation of `a` to `b`.
fn mirrored(set: u8) -> u8 {
    let mut out = set & EQUAL;
    if set & LESS != 0 {
        out |= GREATER;
    }
    if set & GREATER != 0 {
        out |= LESS;
    }
    out
}

/// One representative for all constants of the same type and value: every block may have its own.
fn same_constants(f: &Func) -> HashMap<Val, Val> {
    let mut first: HashMap<(&str, i128), Val> = HashMap::default();
    let mut same = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| b.insts.iter()) {
        if let (Some(d), Op::Const(k)) = (i.dst, &i.op) {
            same.insert(d, *first.entry((i.ty.name(), *k)).or_insert(d));
        }
    }
    same
}

impl Comparisons {
    pub(crate) fn of(f: &Func) -> Comparisons {
        let same_const = same_constants(f);
        let operand = |v: &Val| same_const.get(v).copied().unwrap_or(*v);
        let mut by_result = HashMap::default();
        for i in f.blocks.iter().flat_map(|b| b.insts.iter()) {
            if let (Some(d), Op::Cmp { op, ty, a, b }) = (i.dst, &i.op) {
                // NaN is neither less, equal nor greater.
                if !ty.is_float() {
                    by_result.insert(d, (*op, *ty, operand(a), operand(b)));
                }
            }
        }
        Comparisons { by_result, same_const }
    }

    /// The value `cond` must have where all of `facts` hold, if they decide it.
    pub(crate) fn decided(&self, cond: Val, facts: &HashMap<Val, bool>) -> Option<bool> {
        self.decided_with(cond, facts, &|v| v)
    }

    /// The same for the values the operands of `cond` have on one edge into its block:
    /// `on_edge` replaces a phi of that block by what the edge brings.
    pub(crate) fn decided_with(
        &self,
        cond: Val,
        facts: &HashMap<Val, bool>,
        on_edge: &dyn Fn(Val) -> Val,
    ) -> Option<bool> {
        let &(op, ty, a, b) = self.by_result.get(&cond)?;
        let operand = |v: Val| self.same_const.get(&on_edge(v)).copied().unwrap_or_else(|| on_edge(v));
        let (a, b) = (operand(a), operand(b));
        let mut possible = ANY;
        for (fact, truth) in facts {
            let Some(&(fop, fty, x, y)) = self.by_result.get(fact) else {
                continue;
            };
            if fty != ty {
                continue;
            }
            let set = if *truth { accepted(fop) } else { ANY ^ accepted(fop) };
            if (x, y) == (a, b) {
                possible &= set;
            } else if (x, y) == (b, a) {
                possible &= mirrored(set);
            }
        }
        let asked = accepted(op);
        // An empty set means unreachable code: say nothing.
        match (possible & asked, possible & !asked) {
            (0, 0) => None,
            (_, 0) => Some(true),
            (0, _) => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn func(fact: CmpOp, swapped: bool, asked: CmpOp) -> (Func, Val, Val) {
        let mut f = Func::new("t", vec![FTy::U64, FTy::U64], FTy::Void);
        let (a, b) = if swapped { (1, 0) } else { (0, 1) };
        let known = f.push(0, FTy::Bool, Op::Cmp { op: fact, ty: FTy::U64, a, b });
        let cond = f.push(0, FTy::Bool, Op::Cmp { op: asked, ty: FTy::U64, a: 0, b: 1 });
        (f, known, cond)
    }

    fn ask(fact: CmpOp, swapped: bool, truth: bool, asked: CmpOp) -> Option<bool> {
        let (f, known, cond) = func(fact, swapped, asked);
        let mut facts = HashMap::default();
        facts.insert(known, truth);
        Comparisons::of(&f).decided(cond, &facts)
    }

    #[test]
    fn the_opposite_spelling_is_decided() {
        assert_eq!(ask(CmpOp::Lt, false, true, CmpOp::Ge), Some(false));
        assert_eq!(ask(CmpOp::Lt, false, false, CmpOp::Ge), Some(true));
    }

    #[test]
    fn swapped_operands_are_decided() {
        assert_eq!(ask(CmpOp::Gt, true, true, CmpOp::Lt), Some(true));
        assert_eq!(ask(CmpOp::Lt, true, true, CmpOp::Le), Some(false));
    }

    #[test]
    fn a_weaker_fact_decides_nothing() {
        assert_eq!(ask(CmpOp::Le, false, true, CmpOp::Lt), None);
        assert_eq!(ask(CmpOp::Ne, false, true, CmpOp::Lt), None);
        assert_eq!(ask(CmpOp::Le, false, false, CmpOp::Eq), Some(false));
    }

    #[test]
    fn equal_constants_are_one_operand() {
        let mut f = Func::new("t", vec![FTy::U64], FTy::Void);
        let zero = f.push(0, FTy::U64, Op::Const(0));
        let known = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Gt, ty: FTy::U64, a: 0, b: zero });
        let again = f.push(0, FTy::U64, Op::Const(0));
        let cond = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::U64, a: again, b: 0 });
        let mut facts = HashMap::default();
        facts.insert(known, true);
        assert_eq!(Comparisons::of(&f).decided(cond, &facts), Some(true));
    }

    #[test]
    fn another_type_is_another_question() {
        let (mut f, known, cond) = func(CmpOp::Lt, false, CmpOp::Ge);
        if let Op::Cmp { ty, .. } = &mut f.blocks[0].insts[0].op {
            *ty = FTy::I64;
        }
        let mut facts = HashMap::default();
        facts.insert(known, true);
        assert_eq!(Comparisons::of(&f).decided(cond, &facts), None);
    }
}
