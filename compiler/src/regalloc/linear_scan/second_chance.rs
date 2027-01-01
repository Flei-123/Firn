// SPDX-License-Identifier: MPL-2.0
//! A last look at the values the scan left in the frame.

use super::int_registers::fits;
use super::*;

impl Scan<'_> {
    // The scan never reconsiders an evicted value, although a register other than the one it
    // lost may be free over all of its pieces. Heaviest first: it has the most to gain.
    pub(super) fn retry_unplaced(&mut self, ivs: &[Iv], pref: &[&'static str]) {
        let mut on_reg: Vec<Vec<Iv>> = vec![Vec::new(); pref.len()];
        let mut unplaced: Vec<Iv> = Vec::new();
        for iv in ivs {
            match self.assign.get(&iv.val).and_then(|r| pref.iter().position(|p| p == r)) {
                Some(k) => on_reg[k].push(*iv),
                None => unplaced.push(*iv),
            }
        }
        unplaced.sort_by_key(|iv| (std::cmp::Reverse(iv.weight), iv.start, iv.val));
        for iv in unplaced {
            let free = (0..pref.len()).find(|&k| fits(&iv, pref[k]) && !self.meets_any(&on_reg[k], &iv));
            if let Some(k) = free {
                self.use_register(iv.val, pref[k]);
                on_reg[k].push(iv);
            }
        }
    }
}
