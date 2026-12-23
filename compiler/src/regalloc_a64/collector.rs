// SPDX-License-Identifier: GPL-2.0-only
//! Keeps dead pointers out of the collector's sight. Its scan of registers and stack is conservative: a dead pointer
//! left in a callee-saved register is written into the state block at every save point, and into the frame of every
//! function called from here, and keeps everything reachable from it alive (tests/901_dom_tree_gc.fi).

use super::classes::Class;
use super::live::Live;
use super::ranges::{reads_at, touches, writes_at};
use super::RaA64;
use crate::fir::{Func, Op};
use crate::fx::HashMap;

/// Which classes sit in a register.
type Residents<'a> = HashMap<&'static str, Vec<&'a Class>>;

fn residents<'a>(classes: &'a [Class], got: &[Option<&'static str>]) -> Residents<'a> {
    let mut out: Residents = HashMap::default();
    for (c, r) in classes.iter().zip(got) {
        if let Some(r) = r {
            out.entry(*r).or_default().push(c);
        }
    }
    out
}

fn occupied(at: &Residents, r: &str, lo: u32, hi: u32) -> bool {
    at.get(r).map_or(false, |cs| cs.iter().any(|c| touches(&c.segs, lo, hi)))
}

pub(super) fn hide_dead_pointers(
    f: &Func,
    live: &Live,
    classes: &[Class],
    got: &[Option<&'static str>],
    ra: &mut RaA64,
) {
    let at = residents(classes, got);
    save_points(f, live, &at, ra);
    deaths(live, classes, got, &at, ra);
}

/// `emit_gc_addr` writes `xzr` instead of these registers into the state block.
fn save_points(f: &Func, live: &Live, at: &Residents, ra: &mut RaA64) {
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            let (Some(d), Op::GcAddr { regs: true }) = (i.dst, &i.op) else { continue };
            let p = live.position(bi, ii);
            let dead: Vec<&'static str> =
                ra.saved.iter().copied().filter(|r| !occupied(at, r, reads_at(p), writes_at(p))).collect();
            if !dead.is_empty() {
                ra.safepoints.insert(d, dead);
            }
        }
    }
}

/// Registers to overwrite where the last pointer in them dies. Only at a real instruction: a range that ends at a
/// terminator travels on over the edge. Not when the register gets a new owner right there.
fn deaths(live: &Live, classes: &[Class], got: &[Option<&'static str>], at: &Residents, ra: &mut RaA64) {
    for (c, r) in classes.iter().zip(got) {
        let (Some(r), true, Some(&(_, end))) = (r, c.pointer, c.segs.last()) else { continue };
        let Some(spot) = live.instruction_at(end as usize / 2) else { continue };
        if !ra.saved.contains(r) || occupied(at, r, end + 1, end + 2) {
            continue;
        }
        let here = ra.clears.entry(spot).or_default();
        if !here.contains(r) {
            here.push(r);
        }
    }
}
