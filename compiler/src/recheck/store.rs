// SPDX-License-Identifier: MPL-2.0
//! The state on disk: written after a full check that passed, next to the
//! manifest of its files (`cachemanifest.rs`).

use super::driver::Job;
use super::state::{self, State};
use super::{session, verify};
use crate::cacheextras::Extras;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::{buildcache, Options};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Checks that end with a partial check of every n-th function (`tools/check/run.sh`).
const VERIFY: &str = "FIRN_RECHECK_VERIFY";

/// The cache directory and the `buildcache::resolve_key` of a check.
#[derive(Clone, Copy)]
pub(crate) struct Slot<'a> {
    pub dir: &'a Path,
    pub key: &'a str,
}

impl Slot<'_> {
    fn path(&self) -> PathBuf {
        buildcache::objects_dir(self.dir).join(format!("{}.rc", self.key))
    }

    pub(super) fn load(&self) -> Option<State> {
        let path = self.path();
        let state = state::load(std::fs::read(&path).ok()?)?;
        buildcache::touch(&path);
        Some(state)
    }
}

/// Can a later check be answered in part? Some modes add code of their own to the program.
pub(crate) fn can_follow(opts: &Options) -> bool {
    !opts.test_mode && !crate::target::windows()
}

/// A full check starts.
pub(crate) fn listen() {
    session::begin(None);
}

/// The full check passed.
pub(crate) fn remember(slot: Slot, opts: &Options, world: &World, root: &Path, files: &[SourceFile]) {
    let (found, _) = session::end();
    let mut extras = Extras::of_this_build();
    // The module resolver warns before the front end listens.
    let is_early = extras.warnings.len() != found.warnings.len();
    if crate::contracts::are_used() || is_early {
        return;
    }
    extras.warnings.clear();
    let Some(bytes) = state::build(files, found, &extras.lines()) else { return };
    buildcache::write_atomic(slot.dir, &slot.path(), &bytes);
    let step = std::env::var(VERIFY).ok().and_then(|n| n.parse().ok());
    if let (Some(step), Some(state)) = (step, state::load(bytes)) {
        let job = Job::new(opts, world, root, &state);
        let (report, is_fine) = verify::run(&job, &Rc::new(state), step);
        eprint!("{report}");
        if !is_fine {
            std::process::exit(1);
        }
    }
}
