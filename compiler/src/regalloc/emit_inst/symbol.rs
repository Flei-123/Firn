// SPDX-License-Identifier: MPL-2.0
//! Link-time addresses: vtables, function records, statics.

use super::*;

pub(super) fn emit_vtab_addr(e: &mut Emitter, ra: &Ra, i: &Inst, table: &str) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: vtab without target")?;
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => "rax",
    };
    e.line(&format!("lea {}, [rip + {}]", dr, crate::iface::table_label(table)));
    ra.store_dst(e, d, dr);
    Ok(())
}

// Round 58 (fnval.rs), like `VtabAddr`: `rax` is never the home of a
// value, so the address may be built there.
pub(super) fn emit_fn_ref(e: &mut Emitter, ra: &Ra, i: &Inst, name: &str) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: fnref without target")?;
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => "rax",
    };
    e.line(&format!("lea {}, [rip + {}]", dr, crate::fnval::record_label(name)));
    ra.store_dst(e, d, dr);
    Ok(())
}

// Round 89 (statics.rs), like `FnRef`: a link time constant address.
pub(super) fn emit_global_addr(e: &mut Emitter, ra: &Ra, i: &Inst, name: &str) -> Result<(), String> {
    let d = i.dst.ok_or("internal error: globaladdr without target")?;
    if ra.offset.contains_key(&d) || ra.skipped.contains(&d) {
        return Ok(()); // the symbol stands in the access
    }
    let dr = match ra.a.loc(d) {
        Loc::Reg(r) => r,
        Loc::Slot(_) => "rax",
    };
    e.line(&format!("lea {}, [rip + {}]", dr, crate::statics::label_of(name)));
    ra.store_dst(e, d, dr);
    Ok(())
}
