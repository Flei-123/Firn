// SPDX-License-Identifier: MPL-2.0
//! `--opt-level=release-small`: the checks of `release-safe`, without the
//! passes that buy speed with code octets. Measured on a fUi window
//! (x86-64): together they are about a third of `.text`.
//! `licm` and `loopver` stay: 16 KiB on that window, up to 4x on loop benchmarks.

use crate::opt::PASSES;

/// Passes that copy code (bodies, loops, callees). A new pass of this kind belongs in this list.
const GROWS_CODE: &[&str] = &["vectorize", "unroll", "unroll-runtime", "inline", "inline-leaf", "closure-spec"];

pub(crate) fn grows_code(pass: &str) -> bool {
    debug_assert!(PASSES.iter().any(|p| p.name == pass), "unknown pass {pass}");
    GROWS_CODE.contains(&pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opt::{Level, OptConfig};

    #[test]
    fn every_listed_pass_exists() {
        for name in GROWS_CODE {
            assert!(OptConfig::is_known(name), "{name}");
        }
    }

    #[test]
    fn only_the_size_level_leaves_them_out() {
        let at = |level| OptConfig { level, disabled: Vec::new() };
        assert!(!at(Level::ReleaseSmall).runs("inline"));
        assert!(at(Level::ReleaseSmall).runs("bce"));
        assert!(at(Level::ReleaseSafe).runs("inline"));
    }
}
