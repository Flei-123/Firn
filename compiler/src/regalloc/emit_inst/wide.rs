// SPDX-License-Identifier: MPL-2.0
//! `V256` instructions on the register path (`wide/`).

use super::vector::commutes;
use super::*;
use crate::simd::SimdKind;
use crate::wide::Places;

/// A `V256` lives in the `ymm` register around its `xmm` home, or in 32 octets of the frame.
struct Homes<'a, 'b> {
    ra: &'a Ra<'b>,
    /// The operand whose load was folded into this instruction, and its address.
    folded: Option<(Val, String)>,
}

fn whole(xmm: &str) -> String {
    xmm.replacen('x', "y", 1)
}

impl Places for Homes<'_, '_> {
    fn vector(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        match self.ra.a.place(v) {
            Loc::Reg(r) => whole(r),
            Loc::Slot(off) => {
                e.line(&format!("vmovdqu {}, ymmword ptr [rbp-{}]", scratch, off));
                scratch.to_string()
            }
        }
    }

    fn operand(&self, v: Val) -> String {
        if let Some((_, mem)) = self.folded.as_ref().filter(|f| f.0 == v) {
            return format!("ymmword ptr {}", mem);
        }
        match self.ra.a.place(v) {
            Loc::Reg(r) => whole(r),
            Loc::Slot(off) => format!("ymmword ptr [rbp-{}]", off),
        }
    }

    fn target(&self, d: Val) -> String {
        whole(self.ra.v_work(d))
    }

    fn finish(&self, e: &mut Emitter, d: Val, from: &str) {
        if let Loc::Slot(off) = self.ra.a.loc(d) {
            e.line(&format!("vmovdqu ymmword ptr [rbp-{}], {}", off, from));
        }
    }

    fn half(&self, e: &mut Emitter, v: Val, scratch: &'static str) -> String {
        self.ra.v_reg(e, v, scratch)
    }

    fn finish_half(&self, e: &mut Emitter, d: Val, from: &str) {
        self.ra.v_out(e, d, from);
    }

    fn load_scalar(&self, e: &mut Emitter, to: &str, v: Val) {
        self.ra.load_full(e, to, v);
    }

    fn store_scalar(&self, e: &mut Emitter, d: Val, from: &str) {
        self.ra.store_dst(e, d, from);
    }

    fn address(&self, e: &mut Emitter, v: Val) -> String {
        self.ra.addr_mem(e, v)
    }
}

pub(super) fn emit_wide(e: &mut Emitter, ra: &Ra, i: &Inst) -> Result<(), String> {
    crate::wide::emit(e, &Homes { ra, folded: None }, i)
}

/// A `LoadWide` and the lane instruction right behind it that is its only reader become one: with
/// VEX a memory operand needs no alignment.
pub(in crate::regalloc) fn fold_wide_load(e: &mut Emitter, ra: &Ra, b: &Block, at: usize) -> Result<bool, String> {
    let (Some(load), Some(user)) = (b.insts.get(at), b.insts.get(at + 1)) else { return Ok(false) };
    let Op::Simd { kind: SimdKind::LoadWide, args: from, .. } = &load.op else { return Ok(false) };
    let Op::Simd { kind, args, imm } = &user.op else { return Ok(false) };
    let Some(loaded) = load.dst else { return Ok(false) };
    let single = ra.read.get(loaded as usize).copied() == Some(1);
    if !single || crate::wide::lane_instruction(*kind).is_none() {
        return Ok(false);
    }
    let args = match (args[0] == loaded, args[1] == loaded) {
        (_, true) => args.clone(),
        (true, false) if commutes(*kind) => vec![args[1], args[0]],
        _ => return Ok(false),
    };
    let mem = ra.addr_mem(e, from[0]);
    let joined = Inst { op: Op::Simd { kind: *kind, args, imm: *imm }, ..user.clone() };
    crate::wide::emit(e, &Homes { ra, folded: Some((loaded, mem)) }, &joined)?;
    Ok(true)
}
