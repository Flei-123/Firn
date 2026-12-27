// SPDX-License-Identifier: MPL-2.0
//! The state on disk: written after a full check that passed, next to the
//! manifest of its files (`cachemanifest.rs`).

use super::driver::Job;
use super::session;
use super::state::{self, State};
use super::verify;
use crate::fx::HashMap;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::{buildcache, Options};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Checks that end with a partial check of every n-th function (`tools/check/run.sh`).
const VERIFY: &str = "FIRN_RECHECK_VERIFY";

fn path(dir: &Path, rkey: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{rkey}.rc"))
}

/// Can a later check be answered in part? Some rules look at the whole program.
pub(crate) fn can_follow(opts: &Options) -> bool {
    !opts.test_mode && !crate::target::windows()
}

/// A full check starts.
pub(crate) fn listen() {
    session::begin(None);
}

/// The full check passed.
pub(crate) fn remember(dir: &Path, rkey: &str, opts: &Options, world: &World, root: &Path, files: &[SourceFile]) {
    let (found, _) = session::end();
    if crate::contracts::are_used() {
        return;
    }
    let Some(bytes) = state::build(files, found, &[]) else { return };
    buildcache::write_atomic(dir, &path(dir, rkey), &bytes);
    let step = std::env::var(VERIFY).ok().and_then(|n| n.parse().ok());
    if let (Some(step), Some(state)) = (step, state::load(bytes)) {
        let job = Job { opts, world, path: root, files: without_text(&state), texts: HashMap::default() };
        let (report, is_fine) = verify::run(&job, &Rc::new(state), step);
        eprint!("{report}");
        if !is_fine {
            std::process::exit(1);
        }
    }
}

fn without_text(state: &State) -> Vec<SourceFile> {
    let path = |file: u32| PathBuf::from(&state.files[file as usize].path);
    let imports = |i: usize| state.files[i].imports.iter().map(|(name, file)| (name.clone(), path(*file))).collect();
    (0..state.files.len())
        .map(|i| SourceFile { id: i as u32, path: path(i as u32), src: String::new(), imports: imports(i) })
        .collect()
}
