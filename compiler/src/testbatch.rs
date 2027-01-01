// SPDX-License-Identifier: MPL-2.0
//! `--test-each [options] a.fi b.fi ..`: every file is a `--test` program of its own, as
//! if the compiler was called once per file. Unchanged ones are answered by this process,
//! because starting one per file costs far more than the check itself (docs/TESTRUNNER.md).

use std::path::Path;
use std::process::Command;

use crate::cachemanifest::{self, Lookup};
use crate::filememo::FileMemo;
use crate::{buildcache, driver_error, edition, package_world, pgo, testcache};

pub(crate) const FLAG: &str = "--test-each";

/// Returns 0 if every program passed, 2 on a usage error, 1 otherwise.
pub(crate) fn run(args: &[String]) -> i32 {
    // options must carry their value in the same word (`--x=y`): every other word is a file
    let (options, files): (Vec<String>, Vec<String>) = args.iter().cloned().partition(|a| a.starts_with('-'));
    if files.is_empty() {
        driver_error!("no input file given (.{})", crate::config::FILE_EXT);
        return 2;
    }
    let all = options.iter().any(|a| a == "--test-all");
    let mut base: Vec<String> = options;
    if !all && !base.iter().any(|a| a == "--test") {
        base.insert(0, "--test".to_string());
    }
    let memo = FileMemo::default();
    let mut status = 0;
    for file in &files {
        let mut one = base.clone();
        one.push(file.clone());
        if !all && replay_unchanged(&one, &memo) {
            continue;
        }
        if !compile_and_run(&one) {
            status = 1;
        }
        memo.clear();
    }
    status
}

/// The same question the single call asks first, with the same cache key: `args` has to be
/// word for word what a child would get. Any doubt is a "no", the child then reports it.
fn replay_unchanged(args: &[String], memo: &FileMemo) -> bool {
    replay(args, memo).is_some()
}

fn replay(args: &[String], memo: &FileMemo) -> Option<()> {
    let opts = crate::parse_args(args).ok()?;
    let input = opts.input.as_deref()?;
    let world = package_world::World::ab_file(&input.display().to_string()).ok()?;
    if let Some(root) = world.packages.first() {
        edition::manifest_set(&root.manifest.edition);
    }
    pgo::finish_config(opts.output.as_deref(), Path::new(input)).and_then(|_| pgo::check_target()).ok()?;
    let dir = crate::cache_dir_for(&opts)?;
    let manifests: Vec<String> = world.packages.iter().map(|p| p.manifestpfad.clone()).collect();
    let resolve_key = buildcache::resolve_key(args, &manifests)?;
    let Lookup::Same(key) = cachemanifest::lookup(&dir, &resolve_key, memo) else { return None };
    let head = buildcache::lookup_head(&dir, &key)?;
    testcache::replay_build(&dir, &key).then(|| head.extras.replay())
}

fn compile_and_run(args: &[String]) -> bool {
    match std::env::current_exe().and_then(|exe| Command::new(exe).args(args).status()) {
        Ok(status) => status.success(),
        Err(e) => {
            driver_error!("cannot start the compiler: {}", e);
            false
        }
    }
}
