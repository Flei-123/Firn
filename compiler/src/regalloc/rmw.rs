use super::{Loc, Ra};
use crate::codegen_x86::{size_word, Emitter};
use crate::fir::{BinOp, Block, FTy, Op, Val};

pub(super) struct Rmw {
    sub: bool,
    imm: i64,
    bits: u32,
    addr: Val,
}

fn plain(ra: &Ra, v: Val) -> bool {
    ra.a.imm(v).is_none() && ra.a.cell(v).is_none() && !ra.a.alias.contains_key(&v) && !ra.f.is_secret(v)
}

pub(super) fn rmw_fold(ra: &Ra, b: &Block, at: usize) -> Option<Rmw> {
    if std::env::var_os("FIRN_NO_RMW").is_some() {
        return None;
    }
    let (load, step, store) = (b.insts.get(at)?, b.insts.get(at + 1)?, b.insts.get(at + 2)?);
    let (Op::Load { addr }, Some(loaded)) = (&load.op, load.dst) else { return None };
    let (Op::Bin(bin, x, y), Some(sum)) = (&step.op, step.dst) else { return None };
    let Op::Store { addr: store_addr, val } = &store.op else { return None };
    let ty = load.ty;
    let int_ty = matches!(ty, FTy::I32 | FTy::U32 | FTy::I64 | FTy::U64);
    if !int_ty || step.ty != ty || store.ty != ty || store_addr != addr || *val != sum {
        return None;
    }
    let (step_imm, sub) = match (bin, ra.a.imm(*x), ra.a.imm(*y)) {
        (BinOp::Add, None, Some(k)) if *x == loaded => (k, false),
        (BinOp::Add, Some(k), None) if *y == loaded => (k, false),
        (BinOp::Sub, None, Some(k)) if *x == loaded => (k, true),
        _ => return None,
    };
    let once = |v: Val| ra.read.get(v as usize).copied() == Some(1);
    let free = (at..=at + 2).all(|k| !ra.a.call_saves.contains_key(&(b.id as usize, k)));
    let fits = i32::try_from(step_imm).is_ok();
    (once(loaded) && once(sum) && free && fits && plain(ra, loaded) && plain(ra, sum) && plain(ra, *addr))
        .then_some(Rmw { sub, imm: step_imm, bits: ty.bits(), addr: *addr })
}

pub(super) fn emit_rmw(e: &mut Emitter, ra: &Ra, fold: &Rmw) {
    let mem = match (ra.offset.get(&fold.addr), ra.a.frame_addr.get(&fold.addr), ra.a.place(fold.addr)) {
        (Some(a), _, _) => a.text(),
        (None, Some(off), _) => format!("[rbp-{}]", off),
        (None, None, Loc::Reg(r)) => format!("[{}]", r),
        (None, None, Loc::Slot(_)) => {
            ra.load_full(e, "rcx", fold.addr);
            "[rcx]".to_string()
        }
    };
    let mnemonic = if fold.sub { "sub" } else { "add" };
    e.line(&format!("{} {} {}, {}", mnemonic, size_word(fold.bits), mem, fold.imm));
}
