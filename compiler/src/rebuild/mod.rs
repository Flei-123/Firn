// SPDX-License-Identifier: MPL-2.0
//! A build after a small change: only the changed functions go through the
//! front end, all others come from what the last full build kept (README.md).

mod kept;
mod merge;
mod tables;

use crate::fir::Module;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::recheck::{self, Edited, Slot, Translation};
use crate::{buildcache, target, Emit, Options};
use std::path::Path;

/// What the front end of a full build would hand to the optimizer.
pub(crate) struct Program {
    pub module: Module,
    /// names it in the cache
    pub key: String,
}

pub(crate) enum Outcome {
    /// There were errors, they are printed; the exit code.
    Failed(i32),
    Done(Program),
}

/// Shared objects, headers and foreign platforms need registries of the front
/// end that are not kept; without the optimizer there is debug information
/// about variables, which is not kept either.
pub(crate) fn can_follow(opts: &Options) -> bool {
    recheck::can_follow(opts)
        && matches!(opts.emit, Emit::Exe | Emit::Asm)
        && opts.optimize
        && opts.header.is_none()
        && opts.def_file.is_none()
        && target::x86_64_machine()
        && !target::shared()
        && !target::macos()
        && std::env::var("FIRN_REBUILD").map_or(true, |v| v != "0")
}

/// `None`: only a full build can follow the edit.
pub(crate) fn follow(edited: &Edited) -> Option<Outcome> {
    let translated = edited.translate().and_then(|t| match t {
        Translation::Failed(code) => Ok(Outcome::Failed(code)),
        Translation::Done(mut renewed) => {
            let kept = kept::load(&edited.slot).ok_or("there is no program of a full build")?;
            let module = merge::merge(kept, &mut renewed, edited.opts)?;
            edited.accept(&renewed);
            Ok(Outcome::Done(Program { module, key: renewed.key }))
        }
    });
    match translated {
        Ok(outcome) => {
            buildcache::log("partial build");
            Some(outcome)
        }
        Err(why) => {
            buildcache::log(&format!("full build: {why}"));
            None
        }
    }
}

/// Keeps the program of a full build. Call right after the front end.
pub(crate) fn remember(slot: Slot, opts: &Options, world: &World, root: &Path, files: &[SourceFile], module: &Module) {
    let is_complete = tables::can_be_kept(module);
    if let Some(state) = recheck::remember(slot, opts, world, root, files).filter(|_| is_complete) {
        kept::store(&slot, state, module);
    }
}
