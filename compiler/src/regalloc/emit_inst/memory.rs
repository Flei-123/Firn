// SPDX-License-Identifier: MPL-2.0
//! Loads, stores and address arithmetic.

use super::*;

pub(super) fn emit_alloca(e: &mut Emitter, ra: &Ra, i: &Inst) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: alloca without target")?;
    if ra.a.cell(d).is_some() || ra.a.frame_addr.contains_key(&d) {
        return Ok(()); // promoted or directly addressed cell
    }
    let off = ra
        .a
        .frame
        .alloca_off
        .get(d as usize)
        .copied()
        .flatten()
        .ok_or("internal error: alloca without space")?;
    e.line(&format!("lea rax, [rbp-{}]", off));
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_load(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val) -> Result<(), String> {
    let ty = i.ty;
    let d = i.dst.ok_or("internal error: load without target")?;
    if ra.a.alias.contains_key(&d) {
        // Cell alias: the value is already in the cell register,
        // the only use reads it directly through loc().
        return Ok(());
    }
    let bits = ty.bits().max(8);
    if let Some((r, _)) = ra.a.cell(*addr) {
        // Cell in the register: pull out only the relevant width,
        // directly into the target register when possible.
        let t = match ra.a.loc(d) {
            Loc::Reg(dr) => dr,
            Loc::Slot(_) => "rax",
        };
        match bits {
            8 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 8))),
            16 => e.line(&format!("movzx {}, {}", rn(t, 32), rn(r, 16))),
            32 => e.line(&format!("mov {}, {}", rn(t, 32), rn(r, 32))),
            _ => {
                if t != r {
                    e.line(&format!("mov {}, {}", t, r));
                }
            }
        }
        if t != "rax" {
            return Ok(());
        }
    } else {
        let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
            (Some(addr), _, _) => addr.text(),
            (None, Some(off), _) => format!("[rbp-{}]", off),
            (None, None, Loc::Reg(r)) => format!("[{}]", r),
            (None, None, Loc::Slot(_)) => {
                ra.load_full(e, "rcx", *addr);
                "[rcx]".to_string()
            }
        };
        // Load DIRECTLY into the target register instead of going
        // through rax and copying afterwards. `mov r9, qword ptr [r9]`
        // is correct: the instruction reads the address before it
        // writes the target. That saves one instruction per memory
        // access — in the loop body of matmul those were two of 24.
        let zr = match ra.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "rax",
        };
        match bits {
            8 => e.line(&format!("movzx {}, byte ptr {}", rn(zr, 32), mem)),
            16 => e.line(&format!("movzx {}, word ptr {}", rn(zr, 32), mem)),
            32 => e.line(&format!("mov {}, dword ptr {}", rn(zr, 32), mem)),
            _ => e.line(&format!("mov {}, qword ptr {}", zr, mem)),
        }
        if zr != "rax" {
            return Ok(());
        }
    }
    ra.store_dst(e, d, "rax");
    Ok(())
}

pub(super) fn emit_store(e: &mut Emitter, ra: &Ra, i: &Inst, addr: &Val, val: &Val) -> Result<(), String> {
    let ty = i.ty;
    let bits = ty.bits().max(8);
    if let Some((r, _)) = ra.a.cell(*addr) {
        // The full width is always copied; only the lower `bits`
        // bits are read (uniform access width).
        let o = ra.opnd(*val);
        if o != r {
            e.line(&format!("mov {}, {}", r, o));
        }
    } else {
        let mem = match (ra.offset.get(addr), ra.a.frame_addr.get(addr), ra.a.place(*addr)) {
            (Some(addr), _, _) => addr.text(),
            (None, Some(off), _) => format!("[rbp-{}]", off),
            (None, None, Loc::Reg(r)) => format!("[{}]", r),
            (None, None, Loc::Slot(_)) => {
                ra.load_full(e, "rcx", *addr);
                "[rcx]".to_string()
            }
        };
        let o = ra.opnd_w(*val, bits);
        if o.contains('[') {
            e.line(&format!("mov {}, {}", rn("rax", bits), o));
            e.line(&format!("mov {} {}, {}", size_word(bits), mem, rn("rax", bits)));
        } else {
            e.line(&format!("mov {} {}, {}", size_word(bits), mem, o));
        }
    }
    Ok(())
}

pub(super) fn emit_ptr_add(e: &mut Emitter, ra: &Ra, i: &Inst, base: &Val, off: &Val) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: ptradd without target")?;
    // RUNDE TEMPO 3: siehe `Op::Bin` -- dieselbe Faltung.
    if let Some((br, ir, fact)) = ra.scale.get(&d).copied() {
        let target = match ra.a.loc(d) {
            Loc::Reg(r) => r,
            Loc::Slot(_) => "rax",
        };
        e.line(&format!("lea {}, [{}+{}*{}]", target, br, ir, fact));
        if matches!(ra.a.loc(d), Loc::Slot(_)) {
            ra.store_dst(e, d, "rax");
        }
        return Ok(());
    }
    if let Some(src) = ra.preloader.get(&d).copied() {
        if let Loc::Reg(r) = ra.a.loc(d) {
            ra.load_full(e, r, src);
            return Ok(());
        }
    }
    if ra.offset.contains_key(&d) {
        // The offset sits in the following memory access; the address
        // itself is read nowhere else and needs no `lea`.
        return Ok(());
    }
    // `lea` reads BOTH operands before it writes the target — so a
    // collision between target and offset register is harmless there.
    // Only the `mov`+`add` way needs the detour through rax; that is
    // why the target is chosen optimistically here and taken back in
    // the two `add` branches alone.
    let dreg = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => "rax",
    };
    let reg_of = |v: Val| match (ra.a.imm(v), ra.a.place(v)) {
        (None, Loc::Reg(r)) => Some(r),
        _ => None,
    };
    let off_reg = reg_of(*off);
    let base_reg = reg_of(*base);
    let mut target = dreg;
    if let Some(boff) = ra.a.frame_addr.get(base).copied() {
        // address = rbp - boff + off  -> a single `lea`
        match (ra.a.imm(*off), off_reg) {
            (Some(k), _) => {
                let delta = k - boff as i64;
                if delta >= 0 {
                    e.line(&format!("lea {}, [rbp+{}]", target, delta));
                } else {
                    e.line(&format!("lea {}, [rbp-{}]", target, -delta));
                }
            }
            (None, Some(r)) => e.line(&format!("lea {}, [rbp+{}-{}]", target, r, boff)),
            (None, None) => {
                e.line(&format!("mov rcx, {}", ra.opnd(*off)));
                e.line(&format!("lea {}, [rbp+rcx-{}]", target, boff));
            }
        }
    } else if let (Some(x), Some(k)) = (base_reg, ra.a.imm(*off)) {
        lea_sum(e, target, x, k);
    } else if let (Some(x), Some(y)) = (base_reg, off_reg) {
        e.line(&format!("lea {}, [{}+{}]", target, x, y));
    } else if target != "rax" {
        // The base lies in the frame or is a constant: fetch it to
        // rax once, then ONE `lea` into the target.
        ra.load_full(e, "rax", *base);
        match (ra.a.imm(*off), off_reg) {
            (Some(k), _) => lea_sum(e, target, "rax", k),
            (None, Some(y)) => e.line(&format!("lea {}, [rax+{}]", target, y)),
            (None, None) => {
                e.line(&format!("add rax, {}", ra.opnd(*off)));
                target = "rax";
            }
        }
    } else {
        ra.load_full(e, "rax", *base);
        e.line(&format!("add rax, {}", ra.opnd(*off)));
        target = "rax";
    }
    if target == "rax" {
        ra.store_dst(e, d, "rax");
    }
    Ok(())
}
