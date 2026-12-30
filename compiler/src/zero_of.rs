// SPDX-License-Identifier: MPL-2.0
//! Lowering of `zero_of[T]()`: the all-zero bytes of `T`, with no run-time
//! allocation (the intrinsic itself is typed in `sizeof.rs`).

use crate::fir::{FTy, Op, Val};
use crate::lower::{scalar_fty_pub, Lower};
use crate::types::Type;

/// Above this many stores one `secure_zero` is smaller than the store list.
const MAX_ZERO_STORES: u64 = 32;

/// The result has the shape of `Lower::lower_call`: an aggregate is written to
/// `dest` (or a fresh slot), a scalar is returned as a value.
pub(crate) fn lower(lo: &mut Lower, t: &Type, dest: Option<Val>) -> Option<Val> {
    // no slot for an integer, `bool` or pointer: a store and a load of different widths
    // would keep it alive
    if let Some(ft) = scalar_fty_pub(t).filter(|ft| !matches!(ft, FTy::F32 | FTy::F64)) {
        return Some(lo.constant(ft, 0));
    }
    let size = lo.info.tcx.size_of(t).max(1);
    let align = lo.info.tcx.align_of(t).max(1);
    let addr = match dest {
        Some(d) => d,
        None => lo.alloca(size, align),
    };
    fill(lo, addr, size, align);
    match scalar_fty_pub(t) {
        Some(ft) => Some(lo.load(ft, addr)),
        None => Some(addr),
    }
}

/// Plain stores, so that the optimizer can split and forward them.
fn fill(lo: &mut Lower, addr: Val, size: u64, align: u64) {
    let unit = align.min(8);
    let count = size / unit;
    if count > MAX_ZERO_STORES {
        let n = lo.constant(FTy::U64, size as i128);
        lo.push_void(FTy::Void, Op::SecureZero { addr, size: n });
        return;
    }
    let ft = match unit {
        1 => FTy::U8,
        2 => FTy::U16,
        4 => FTy::U32,
        _ => FTy::U64,
    };
    for i in 0..count {
        let at = lo.elem_addr_const(addr, unit, i);
        let zero = lo.constant(ft, 0);
        lo.store(ft, at, zero);
    }
}
