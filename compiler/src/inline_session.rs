// SPDX-License-Identifier: MPL-2.0
//! One caller while the inliner embeds bodies into it.
//!
//! An embedded body belongs right behind its call (`inline::reorder_blocks`
//! says why), and block numbers are positions. Moving the blocks after every
//! embedding rewrites the whole function each time, so during the session new
//! blocks stay at the end and only `order` knows their place. `close` puts
//! them there once, with the same result.

use crate::fir::Func;
use crate::inline::{apply_block_order, embed_blocks};

pub(crate) struct Session {
    /// Block numbers in the order the finished function will have.
    order: Vec<u32>,
    insts: usize,
    changed: bool,
}

impl Session {
    /// `None`: the block numbers of `f` are no positions, nothing can be embedded.
    pub fn open(f: &Func) -> Option<Session> {
        let numbered = f.blocks.iter().enumerate().all(|(i, b)| b.id as usize == i);
        numbered.then(|| Session {
            order: (0..f.blocks.len() as u32).collect(),
            insts: f.inst_count(),
            changed: false,
        })
    }

    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// Instructions of the caller now.
    pub fn insts(&self) -> usize {
        self.insts
    }

    /// Embeds `body` at the call at instruction `ii` of the block at position
    /// `at`. Returns how many blocks follow it now that were not there before.
    pub fn embed(&mut self, f: &mut Func, body: &Func, at: usize, ii: usize) -> usize {
        let bi = self.order[at] as usize;
        let blocks = f.blocks.len();
        // the slots of the body go into the entry block, the rest behind the call
        let touched = |f: &Func| -> usize {
            let entry = if bi == 0 { 0 } else { f.blocks[0].insts.len() };
            entry + f.blocks[bi].insts.len() + f.blocks[blocks..].iter().map(|b| b.insts.len()).sum::<usize>()
        };
        let before = touched(f);
        let new = embed_blocks(f, body, bi, ii, None);
        self.insts = self.insts + touched(f) - before;
        let added = new.len();
        self.changed |= added > 0;
        self.order.splice(at + 1..at + 1, new);
        added
    }

    /// The caller as it would be if the session ended here.
    pub fn snapshot(&self, f: &Func) -> Func {
        let mut copy = f.clone();
        if self.changed {
            apply_block_order(&mut copy, &self.order);
        }
        copy
    }

    /// Brings the blocks into their order. Returns whether something was embedded.
    pub fn close(self, f: &mut Func) -> bool {
        if self.changed {
            apply_block_order(f, &self.order);
        }
        self.changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::{BinOp, FTy, Module, Op, Term};
    use crate::inline::inline_one;

    /// `fn pick(c) { if c { return 1 } return 2 }`
    fn pick() -> Func {
        let mut f = Func::new("pick", vec![FTy::Bool], FTy::I32);
        let (yes, no) = (f.add_block(), f.add_block());
        f.set_term(0, Term::BrCond { cond: 0, then_bb: yes, else_bb: no });
        for (block, value) in [(yes, 1), (no, 2)] {
            let v = f.push(block, FTy::I32, Op::Const(value));
            f.set_term(block, Term::Ret(Some(v)));
        }
        f
    }

    /// Two calls in two blocks, a phi behind them.
    fn caller() -> Func {
        let mut f = Func::new("main", vec![FTy::Bool], FTy::I32);
        let (left, join) = (f.add_block(), f.add_block());
        let call = || Op::Call { name: "pick".into(), args: vec![0] };
        let a = f.push(0, FTy::I32, call());
        f.set_term(0, Term::BrCond { cond: 0, then_bb: left, else_bb: join });
        let b = f.push(left, FTy::I32, call());
        f.set_term(left, Term::Br(join));
        let phi = f.push(join, FTy::I32, Op::Phi { incoming: vec![(0, a), (left, b)] });
        let sum = f.push(join, FTy::I32, Op::Bin(BinOp::Add, phi, a));
        f.set_term(join, Term::Ret(Some(sum)));
        f
    }

    #[test]
    fn a_session_ends_like_single_embeddings() {
        let mut one_by_one = Module::new();
        one_by_one.funcs = vec![caller(), pick()];
        let mut together = one_by_one.clone();

        inline_one(&mut one_by_one, 0, 0, 0, 1);
        inline_one(&mut one_by_one, 0, 5, 0, 1);

        let body = together.funcs[1].clone();
        let mut session = Session::open(&together.funcs[0]).unwrap();
        assert_eq!(session.embed(&mut together.funcs[0], &body, 0, 0), 4);
        assert_eq!(session.embed(&mut together.funcs[0], &body, 5, 0), 4);
        assert_eq!(session.insts(), one_by_one.funcs[0].inst_count());
        assert!(session.close(&mut together.funcs[0]));
        assert_eq!(together.to_text(), one_by_one.to_text());
    }
}
