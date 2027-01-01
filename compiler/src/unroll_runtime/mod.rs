// SPDX-License-Identifier: MPL-2.0
//! Unrolls small counted loops whose trip count is only known at run time.
//! Loops with a constant count are handled by `crate::unroll`.
//! `FIRN_NO_UNROLL=1` and `FIRN_NO_UNROLL_RUNTIME=1` switch it off.

mod apply;
mod find;
mod profit;

use crate::fir::Func;
use crate::fx::HashSet;

const MAX_LOOPS: usize = 16;

pub fn run(f: &mut Func) -> usize {
    let off = ["FIRN_NO_UNROLL", "FIRN_NO_UNROLL_RUNTIME"].iter().any(|v| std::env::var_os(v).is_some());
    if off || f.constant_time || !f.secret.is_empty() || !f.has_phi() || crate::pgo::weights::func_cold(f) {
        return 0;
    }
    // The unrolled loop has the same shape as its source; never take it twice.
    let mut done: HashSet<usize> = HashSet::default();
    let mut n = 0;
    while n < MAX_LOOPS {
        let Some(l) = find::find(f, &done) else { break };
        done.insert(l.head);
        done.insert(apply::apply(f, &l));
        n += 1;
    }
    n
}
