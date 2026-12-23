// SPDX-License-Identifier: MPL-2.0
//! Caller-saved registers that are stored and restored around a call.

use super::*;

impl Scan<'_> {
    // ROUND TEMPO 12: the saves per call. Only values from `save_set`
    // that really kept a caller-saved register, and only at
    // calls really inside their interval. The interval is a
    // superset of the lifetime; a value that is already dead at the call is
    // saved for nothing, but never wrongly: the register belongs to it alone
    // over the whole interval.
    //
    // ONE EXCEPTION is mandatory: the target of the call. If it is merged with
    // a saved value (`x = f(x)` in a loop), it stands
    // in the same register, and restoring would overwrite the result.
    //
    // Returns which value owns the slot named in a save entry (the frame
    // is compacted afterwards, and the entries have to follow their values).
    pub(super) fn plan_call_saves(&mut self) -> HashMap<u64, Val> {
        let f = self.f;
        let mut save_owner: HashMap<u64, Val> = HashMap::default();
        let mut sv: Vec<Val> = self.save_set.iter().copied().collect();
        sv.sort_unstable();
        if sv.is_empty() {
            return save_owner;
        }
        for &(p, _, bi, ii) in self.clob.calls.iter() {
            let dst_reg = f.blocks[bi].insts[ii].dst.and_then(|d| match self.alloc.loc(d) {
                Loc::Reg(r) => Some(r),
                _ => None,
            });
            let mut list: Vec<(&'static str, u64, FTy)> = Vec::new();
            for &v in &sv {
                let vi = v as usize;
                // With gaps (TEMPO 13) the register belongs to the value only
                // on its pieces -- saving happens only where the call
                // really lies IN a piece. Otherwise the
                // restore could overwrite another value.
                let inside = if self.holes {
                    // `a <= p`: a piece that begins AT the call lives into
                    // the block (block start == place of the call).
                    // If the value is the target of the call, the exception
                    // `dst_reg` below catches that.
                    self.segs[vi].iter().any(|&(a, z)| a <= p && p < z)
                } else {
                    self.spans.start[vi] < p && p < self.spans.end[vi]
                };
                if std::env::var_os("FIRN_CS_DBG").is_some() {
                    eprintln!("CSDBG {} call@{} v=%{} inside={} loc={:?} segs={:?} off={:?}", f.name, p, v, inside, self.alloc.loc(v), self.segs[vi], self.alloc.frame.slot.get(vi));
                }
                if !inside {
                    continue;
                }
                let r = match self.alloc.loc(v) {
                    Loc::Reg(r) => r,
                    _ => continue,
                };
                if CALLEE_SAVED.contains(&r) || Some(r) == dst_reg {
                    continue;
                }
                if list.iter().any(|(q, _, _)| *q == r) {
                    continue;
                }
                let off = self.alloc.frame.slot.get(vi).copied().unwrap_or(0);
                if off == 0 {
                    continue;
                }
                list.push((r, off, f.val_ty(v)));
                save_owner.insert(off, v);
            }
            if !list.is_empty() {
                self.alloc.call_saves.insert((bi, ii), list);
            }
        }
        save_owner
    }
}
