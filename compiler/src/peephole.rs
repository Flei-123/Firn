// SPDX-License-Identifier: MPL-2.0
//! **ROUND 82** — the three things the optimizer was leaving on the table.
//!
//! Found the way the round asked for it: small Firn programs, `objdump -d`
//! next to what `gcc -O2` makes of the same C. Three differences were real,
//! everything else the existing passes already had (`lea` for address
//! arithmetic, `imul` by a power of two as `shl`, common subexpressions, the
//! fusion of `cmp` and `jcc` for a comparison that a `brcond` reads directly).
//!
//! **1. A NEGATED COMPARISON.** `if !(a < b)` came out as
//!
//! ```text
//!     cmp r8, r9 ; setl al ; movzx r10d, al ; mov rax, r10
//!     xor eax, 1 ; mov r9, rax ; test r9b, r9b ; jnz .L
//! ```
//!
//! eight instructions, where `gcc -O2` writes `cmp rdi, rsi ; jge .L`. The
//! `not` of a comparison IS a comparison — with the opposite operator. Two
//! instructions instead of eight.
//!
//! **FLOATING POINT DOES NOT JOIN IN.** `!(a < b)` and `a >= b` are the same
//! thing for integers and DIFFERENT things for IEEE-754: with a NaN on either
//! side `a < b` is false, so `!(a < b)` is true, while `a >= b` is false as
//! well. Every ordering comparison with NaN is false, and inverting the
//! operator would quietly break that. The guard is `!ty.is_float()`.
//!
//! **2. `brcond` OVER A NEGATION.** `if !flag` for a `flag` that is not a
//! comparison stays `xor 1 ; test ; jnz`. The negation is unnecessary: a
//! branch that swaps its two targets does the same. That also catches the
//! case where the negated thing is a call result or a loaded octet.
//!
//! **3. UNSIGNED DIVISION AND REMAINDER BY A POWER OF TWO.** `a / 8` on a
//! `u64` produced
//!
//! ```text
//!     mov r9, 8 ; mov rax, r8 ; mov rcx, r9 ; xor edx, edx ; div rcx
//! ```
//!
//! with a `div` in it, and `div r64` costs some 20 to 40 cycles on this
//! processor against one for `shr`. `a % 8` was the same instruction with
//! `rdx` read instead of `rax`. `gcc -O2` writes `shr rax, 3` and
//! `and eax, 7`.
//!
//! **ONLY UNSIGNED.** For a signed type the two are NOT the same: C and Firn
//! round towards zero, an arithmetic right shift rounds towards minus
//! infinity, so `-1 / 2` is `0` and `-1 >> 1` is `-1`. The correct signed
//! sequence needs a bias (`sar`/`add`/`sar`) and three more instructions;
//! it is not in this round and is named as open in `docs/ROUND82.md` §7.

use crate::fir::{BinOp, CmpOp, FTy, Func, Inst, Op, Term, UnOp, Val};
use crate::fx::HashMap;

/// Which comparison is the negation of this one?
fn invert(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Eq => CmpOp::Ne,
        CmpOp::Ne => CmpOp::Eq,
        CmpOp::Lt => CmpOp::Ge,
        CmpOp::Ge => CmpOp::Lt,
        CmpOp::Le => CmpOp::Gt,
        CmpOp::Gt => CmpOp::Le,
    }
}

/// `Some(k)` when `v == 1 << k` and `k >= 1`.
fn log2_exact(v: i128) -> Option<u32> {
    if v <= 1 {
        return None;
    }
    if v & (v - 1) != 0 {
        return None;
    }
    Some(v.trailing_zeros())
}

/// Runs all three transformations; the return value is how many places
/// changed (for `OptStats`).
pub(crate) fn run(f: &mut Func) -> usize {
    let mut changed = 0usize;

    // ---- the tables this pass reads --------------------------------------
    // constants, comparisons and negations, each by their result value
    let mut consts: HashMap<Val, i128> = HashMap::default();
    let mut cmps: HashMap<Val, (CmpOp, FTy, Val, Val)> = HashMap::default();
    let mut nots: HashMap<Val, Val> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            match &i.op {
                Op::Const(c) => {
                    consts.insert(d, *c);
                }
                Op::Cmp { op, ty, a, b: b2 } => {
                    cmps.insert(d, (*op, *ty, *a, *b2));
                }
                Op::Un(UnOp::Not, x) if i.ty == FTy::Bool => {
                    nots.insert(d, *x);
                }
                _ => {}
            }
        }
    }

    // ---- 1. `not` of a comparison -> the inverted comparison --------------
    for b in f.blocks.iter_mut() {
        for i in b.insts.iter_mut() {
            let src = match (&i.op, i.ty) {
                (Op::Un(UnOp::Not, x), FTy::Bool) => *x,
                _ => continue,
            };
            if let Some((op, ty, a, b2)) = cmps.get(&src).copied() {
                // IEEE-754: with a NaN every ordering comparison is false, so
                // `!(a < b)` and `a >= b` are different things. Integers only.
                if ty.is_float() {
                    continue;
                }
                i.op = Op::Cmp { op: invert(op), ty, a, b: b2 };
                changed += 1;
            }
        }
    }

    // ---- 2. `brcond` over a negation -> swap the two targets --------------
    //
    // Repeated until nothing moves: `!!x` is two negations, and the second
    // pass through takes the second one.
    let mut again = true;
    while again {
        again = false;
        for b in f.blocks.iter_mut() {
            if let Term::BrCond { cond, then_bb, else_bb } = b.term {
                if let Some(x) = nots.get(&cond).copied() {
                    b.term = Term::BrCond { cond: x, then_bb: else_bb, else_bb: then_bb };
                    changed += 1;
                    again = true;
                }
            }
        }
    }

    // ---- 2b. ROUND TEMPO 11: the constant belongs on the RIGHT ------------
    //
    // `4 * i` and `i * 4` are the same, but only the second form is seen by the
    // generator: it asks `imm(b)`, and `imm(a)` does not interest it. In the
    // MP3 decoder there therefore stood
    //
    //     mov  $0x4,%r10
    //     imul %r8d,%r10d
    //
    // where `lea r10,[r8*4]` could have stood -- 0.8 million instructions, and
    // the same for `+`, `&`, `|`, `^`.
    //
    // INTEGERS only. For floating-point numbers `+` and `*` are likewise
    // commutative (both round symmetrically), but there the generator
    // has its own swap at the place where it knows the destination register
    // (round TEMPO); nobody needs two answers to the same
    // question.
    for b in f.blocks.iter_mut() {
        for i in b.insts.iter_mut() {
            if i.ty.is_float() || i.ty.is_vector() {
                continue;
            }
            let (op, x, y) = match &i.op {
                Op::Bin(
                    op @ (BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor),
                    x,
                    y,
                ) => (*op, *x, *y),
                _ => continue,
            };
            if consts.contains_key(&x) && !consts.contains_key(&y) {
                i.op = Op::Bin(op, y, x);
                changed += 1;
            }
        }
    }

    // ---- 3. unsigned `/` and `%` by a power of two ------------------------
    //
    // A new instruction is needed for the shift amount resp. the mask, and it
    // has to stand IN FRONT of the place that reads it. Collected first, then
    // inserted -- rewriting a `Vec` while iterating over it is how one loses
    // an index.
    struct Edit {
        block: usize,
        at: usize,
        /// `true` = `shr`, `false` = `and`
        shift: bool,
        ty: FTy,
        a: Val,
        dst: Val,
        imm: i128,
    }
    let mut edits: Vec<Edit> = Vec::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let d = match i.dst {
                Some(d) => d,
                None => continue,
            };
            let (op, a, b2) = match &i.op {
                Op::Bin(op @ (BinOp::Div | BinOp::Rem), a, b2) => (*op, *a, *b2),
                _ => continue,
            };
            // Signed rounds towards zero, `sar` towards minus infinity —
            // see the header. Floating point has no `Rem` and its `Div` is
            // not this instruction.
            if i.ty.signed() || i.ty.is_float() {
                continue;
            }
            let k = match consts.get(&b2).copied().and_then(log2_exact) {
                Some(k) => k,
                None => continue,
            };
            if k >= i.ty.bits() {
                continue;
            }
            if op == BinOp::Div {
                edits.push(Edit { block: bi, at: ii, shift: true, ty: i.ty, a, dst: d, imm: k as i128 });
            } else {
                let mask = (1i128 << k) - 1;
                edits.push(Edit { block: bi, at: ii, shift: false, ty: i.ty, a, dst: d, imm: mask });
            }
        }
    }
    if !edits.is_empty() {
        // From the back, so that the indices in front stay right.
        edits.sort_by(|x, y| (y.block, y.at).cmp(&(x.block, x.at)));
        for e in edits {
            let cv = f.new_val_pub(e.ty);
            let here = f.blocks[e.block].insts[e.at].loc;
            let cinst = Inst::like(Some(cv), e.ty, Op::Const(e.imm), here);
            let newop = if e.shift {
                Op::Bin(BinOp::Shr, e.a, cv)
            } else {
                Op::Bin(BinOp::And, e.a, cv)
            };
            let blk = &mut f.blocks[e.block];
            blk.insts[e.at] = Inst::like(Some(e.dst), e.ty, newop, here);
            blk.insts.insert(e.at, cinst);
            changed += 1;
        }
    }

    changed + doubling_by_addition(f, &consts) + casts_past_masks(f, &consts)
}

/// `(x & 255) as u8` -> `x as u8`: the cast drops the same bits, and a loop that stores the bytes
/// needs no wider lanes for the mask.
fn casts_past_masks(f: &mut Func, consts: &HashMap<Val, i128>) -> usize {
    let mut masked: HashMap<Val, (Val, i128)> = HashMap::default();
    for i in f.blocks.iter().flat_map(|b| &b.insts) {
        if let (Some(d), Op::Bin(BinOp::And, x, m)) = (i.dst, &i.op) {
            if let Some(&mask) = consts.get(m) {
                masked.insert(d, (*x, mask));
            }
        }
    }
    let mut changed = 0;
    for i in f.blocks.iter_mut().flat_map(|b| b.insts.iter_mut()) {
        let Op::Cast { src, from } = &mut i.op else { continue };
        let integers = i.ty.is_int() && from.is_int() && i.ty.bits() < from.bits();
        let Some(&(x, mask)) = masked.get(src) else { continue };
        let kept = (1i128 << i.ty.bits().min(64)) - 1;
        if integers && mask & kept == kept {
            *src = x;
            changed += 1;
        }
    }
    changed
}

/// `2.0 * x` -> `x + x`: the same result bit for bit (NaN, infinities and subnormals included),
/// without the constant that every evaluation would have to load.
fn doubling_by_addition(f: &mut Func, consts: &HashMap<Val, i128>) -> usize {
    let mut changed = 0;
    for i in f.blocks.iter_mut().flat_map(|b| b.insts.iter_mut()) {
        let two = match i.ty {
            FTy::F64 => i128::from(2f64.to_bits()),
            FTy::F32 => i128::from(2f32.to_bits()),
            _ => continue,
        };
        let Op::Bin(BinOp::Mul, a, b) = i.op else { continue };
        let x = match (consts.get(&a) == Some(&two), consts.get(&b) == Some(&two)) {
            (true, false) => b,
            (false, true) => a,
            _ => continue,
        };
        i.op = Op::Bin(BinOp::Add, x, x);
        changed += 1;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{Block, Module, Term};

    fn one(f: &mut Func) -> usize {
        run(f)
    }

    #[test]
    fn negated_comparison_becomes_the_opposite_one() {
        let mut f = Func::new("t", vec![FTy::I64, FTy::I64], FTy::Bool);
        let a = f.param_val(0);
        let b = f.param_val(1);
        let c = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::I64, a, b });
        let n = f.push(0, FTy::Bool, Op::Un(UnOp::Not, c));
        f.set_term(0, Term::Ret(Some(n)));
        assert_eq!(one(&mut f), 1);
        let last = f.blocks[0].insts.last().unwrap();
        assert!(
            matches!(last.op, Op::Cmp { op: CmpOp::Ge, .. }),
            "{:?}",
            last.op
        );
    }

    #[test]
    fn a_float_comparison_stays_as_it_is() {
        // NaN: `!(a < b)` is true, `a >= b` is false. Inverting would be wrong.
        let mut f = Func::new("t", vec![FTy::F64, FTy::F64], FTy::Bool);
        let a = f.param_val(0);
        let b = f.param_val(1);
        let c = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Lt, ty: FTy::F64, a, b });
        let n = f.push(0, FTy::Bool, Op::Un(UnOp::Not, c));
        f.set_term(0, Term::Ret(Some(n)));
        assert_eq!(one(&mut f), 0);
    }

    #[test]
    fn unsigned_division_by_eight_becomes_a_shift() {
        let mut f = Func::new("t", vec![FTy::U64], FTy::U64);
        let a = f.param_val(0);
        let e = f.push(0, FTy::U64, Op::Const(8));
        let q = f.push(0, FTy::U64, Op::Bin(BinOp::Div, a, e));
        f.set_term(0, Term::Ret(Some(q)));
        assert_eq!(one(&mut f), 1);
        assert!(f.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Bin(BinOp::Shr, ..))));
        assert!(!f.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Bin(BinOp::Div, ..))));
    }

    #[test]
    fn a_mask_goes_when_the_cast_drops_the_same_bits() {
        for (mask, goes) in [(255, true), (0xfff, true), (127, false)] {
            let mut f = Func::new("t", vec![FTy::U64], FTy::U8);
            let a = f.param_val(0);
            let m = f.push(0, FTy::U64, Op::Const(mask));
            let low = f.push(0, FTy::U64, Op::Bin(BinOp::And, a, m));
            let c = f.push(0, FTy::U8, Op::Cast { src: low, from: FTy::U64 });
            f.set_term(0, Term::Ret(Some(c)));
            one(&mut f);
            let src = if goes { a } else { low };
            assert!(matches!(f.blocks[0].insts[2].op, Op::Cast { src: s, .. } if s == src));
        }
    }

    #[test]
    fn unsigned_remainder_by_eight_becomes_a_mask() {
        let mut f = Func::new("t", vec![FTy::U32], FTy::U32);
        let a = f.param_val(0);
        let e = f.push(0, FTy::U32, Op::Const(8));
        let q = f.push(0, FTy::U32, Op::Bin(BinOp::Rem, a, e));
        f.set_term(0, Term::Ret(Some(q)));
        assert_eq!(one(&mut f), 1);
        let masked = f.blocks[0]
            .insts
            .iter()
            .any(|i| matches!(i.op, Op::Bin(BinOp::And, ..)));
        assert!(masked);
        assert!(f.blocks[0].insts.iter().any(|i| matches!(i.op, Op::Const(7))));
    }

    #[test]
    fn signed_division_stays_a_division() {
        // -1 / 2 == 0, but -1 >> 1 == -1.
        let mut f = Func::new("t", vec![FTy::I64], FTy::I64);
        let a = f.param_val(0);
        let e = f.push(0, FTy::I64, Op::Const(2));
        let q = f.push(0, FTy::I64, Op::Bin(BinOp::Div, a, e));
        f.set_term(0, Term::Ret(Some(q)));
        assert_eq!(one(&mut f), 0);
    }

    #[test]
    fn doubling_a_float_needs_no_constant() {
        for (ty, two, three) in [
            (FTy::F64, 2f64.to_bits() as i128, 3f64.to_bits() as i128),
            (FTy::F32, 2f32.to_bits() as i128, 3f32.to_bits() as i128),
        ] {
            let mut f = Func::new("t", vec![ty], ty);
            let x = f.param_val(0);
            let c2 = f.push(0, ty, Op::Const(two));
            let c3 = f.push(0, ty, Op::Const(three));
            f.push(0, ty, Op::Bin(BinOp::Mul, c2, x));
            f.push(0, ty, Op::Bin(BinOp::Mul, x, c3));
            assert_eq!(one(&mut f), 1);
            assert!(matches!(f.blocks[0].insts[2].op, Op::Bin(BinOp::Add, a, b) if a == x && b == x));
        }
    }

    #[test]
    fn brcond_over_a_negation_swaps_the_targets() {
        let mut f = Func::new("t", vec![FTy::Bool], FTy::I32);
        let a = f.param_val(0);
        let n = f.push(0, FTy::Bool, Op::Un(UnOp::Not, a));
        let b1 = f.add_block();
        let b2 = f.add_block();
        f.set_term(0, Term::BrCond { cond: n, then_bb: b1, else_bb: b2 });
        let z = f.push(b1, FTy::I32, Op::Const(1));
        f.set_term(b1, Term::Ret(Some(z)));
        let o = f.push(b2, FTy::I32, Op::Const(0));
        f.set_term(b2, Term::Ret(Some(o)));
        assert_eq!(one(&mut f), 1);
        match f.blocks[0].term {
            Term::BrCond { cond, then_bb, else_bb } => {
                assert_eq!(cond, a);
                assert_eq!(then_bb, b2);
                assert_eq!(else_bb, b1);
            }
            ref t => panic!("{:?}", t),
        }
    }

    #[test]
    fn the_module_still_builds_after_the_pass() {
        let mut m = Module::new();
        let mut f = Func::new("main", vec![], FTy::I32);
        let a = f.push(0, FTy::U64, Op::Const(100));
        let e = f.push(0, FTy::U64, Op::Const(16));
        let q = f.push(0, FTy::U64, Op::Bin(BinOp::Rem, a, e));
        let c = f.push(0, FTy::I32, Op::Cast { src: q, from: FTy::U64 });
        f.set_term(0, Term::Ret(Some(c)));
        run(&mut f);
        m.funcs.push(f);
        let _: &Block = &m.funcs[0].blocks[0];
        assert!(crate::codegen_x86::emit(&m).is_ok());
    }
}
