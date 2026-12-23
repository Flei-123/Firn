// SPDX-License-Identifier: MPL-2.0
//! Floating-point values that need no integer register: pool constants and cells in an `xmm`.

use super::*;

// ROUND TEMPO 6 -- FLOATING-POINT CONSTANTS INTO THE POOL.
//
// They then need neither a register nor a slot: every use reads them
// as a memory operand from `.rodata`. Condition: the value is touched ONLY
// in the floating-point path of the output (otherwise someone would fetch it with `mov`
// from a slot that does not exist) and is not `secret`.
pub(super) fn pool_constants(f: &Func, fp_ok: &[bool]) -> HashMap<Val, (String, bool)> {
    let nv = f.val_types.len();
    let mut fconst: HashMap<Val, (String, bool)> = HashMap::default();
    let only_here = match std::env::var("FIRN_FPOOL_ONLY") {
        Ok(v) => f.name.contains(&v),
        Err(_) => true,
    };
    if std::env::var_os("FIRN_NO_FPOOL").is_some() || !only_here {
        return fconst;
    }
    // ROUND 92 APPLIES HERE TOO: after the resolution of the `phi` nodes
    // a value may be written SEVERAL TIMES -- a loop variable that
    // starts at `1.0` has the `const` in the pre-header and a copy on the
    // back edge, both to the SAME value. Whoever puts such a value into the
    // pool reads the 1.0 forever in the loop -- measured:
    // `math.powi(2.0, 10)` gave 1.0 instead of 1024.0. So only values with EXACTLY
    // ONE write site (the same rule as in `immediate_consts`).
    let mut defs: HashMap<Val, u32> = HashMap::default();
    for b in &f.blocks {
        for i in &b.insts {
            if let Some(d) = i.dst {
                *defs.entry(d).or_insert(0) += 1;
            }
        }
    }
    for b in &f.blocks {
        for i in &b.insts {
            if let (Some(d), Op::Const(c)) = (i.dst, &i.op) {
                if !i.ty.is_float() || f.is_secret(d) {
                    continue;
                }
                if defs.get(&d).copied().unwrap_or(0) != 1 {
                    continue;
                }
                if (d as usize) >= nv || !fp_ok[d as usize] {
                    continue;
                }
                let single = i.ty == FTy::F32;
                let bits = i.ty.truncate(*c) as u64
                    & if single { 0xffff_ffff } else { u64::MAX };
                let label = crate::fpool::intern(bits, single);
                fconst.insert(d, (label, single));
            }
        }
    }
    fconst
}

// ROUND TEMPO 2 -- FLOATING-POINT CELLS INTO AN `xmm`.
//
// A cell is an `alloca` that holds a variable (loop sum,
// counter). Until now it could only get an INTEGER register: an
// `f32` sum then travelled with every access via `movd` between `r13` and
// the arithmetic unit -- or, if no register was free, stayed entirely in its
// slot. Measured in the sound decoder: `synth` holds eight
// sums and therefore went into the frame and back sixteen times per iteration.
//
// A cell may go into the SSE class if it holds a floating-point number AND
// every value that is loaded from it is read only in the floating-point path of the output
// (`fp_taugt` -- the same condition that fixed the bug from
// round XMM 3: the calling convention copies aggregates
// eight bytes at a time and reads an `f64` with `mov` in doing so).
pub(super) fn float_cells(f: &Func, cells: &HashMap<Val, FTy>, fp_ok: &[bool]) -> crate::fx::HashSet<Val> {
    let nv = f.val_types.len();
    let mut fp_cells: crate::fx::HashSet<Val> = crate::fx::HashSet::default();
    if std::env::var_os("FIRN_NO_FP_CELLS").is_none() {
        for (&c, t) in cells.iter() {
            if !t.is_float() {
                continue;
            }
            let mut gut = true;
            for b in &f.blocks {
                for i in &b.insts {
                    if let (Op::Load { addr }, Some(d)) = (&i.op, i.dst) {
                        if *addr == c && ((d as usize) >= nv || !fp_ok[d as usize]) {
                            gut = false;
                        }
                    }
                }
            }
            if gut {
                fp_cells.insert(c);
            }
            if std::env::var_os("FIRN_FPCELL_DEBUG").is_some() {
                eprintln!("FPCELL {} cell={} type={} suitable={}", f.name, c, t.name(), gut);
            }
        }
    }
    fp_cells
}
