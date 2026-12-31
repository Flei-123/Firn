//! Which loaded files belong to the program being built. Libraries, dependency
//! packages and the embedded runtimes are somebody else's code.

use std::collections::HashSet;
use std::path::Path;

use crate::modules::{self, SourceFile};
use crate::package_world::{self, World};
use crate::{gc, gcfree};

pub(crate) fn ids(files: &[SourceFile], world: &World) -> HashSet<u32> {
    let cwd = package_world::cwd();
    let package_of = |p: &Path| world.package_of(&package_world::absolute(&p.display().to_string(), &cwd));
    let root_package = files.first().and_then(|f| package_of(&f.path));
    let libraries = modules::LibraryDirs::find();
    files
        .iter()
        .filter(|f| !is_runtime(&f.path) && !libraries.holds(&f.path))
        .filter(|f| world.is_empty() || package_of(&f.path) == root_package)
        .map(|f| f.id)
        .collect()
}

// The embedded runtimes carry repository-relative paths that may exist on disk.
pub(crate) fn is_runtime(path: &Path) -> bool {
    path == Path::new(gc::RUNTIME_PATH) || path == Path::new(gcfree::RUNTIME_PATH)
}
