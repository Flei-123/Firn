// SPDX-License-Identifier: MPL-2.0
//! What a cache entry needs besides the sources of the modules: the files and
//! variables the build read (`__include_str`, `__env_or`), which have to be
//! unchanged for a hit, and the warnings it printed, which a hit prints again.
//!
//! A kernel build has thousands of warnings, so this is a file of its own
//! (`objects/<digest>.extras`) and the head of the entry only names it.

use crate::buildcache::{self, Input};
use crate::keyhash::digest_hex;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAGIC: &str = "FIRNEXTRAS1";

/// Exactly the bytes written to stderr, one entry per warning.
static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub deps: Vec<Input>,
    pub warnings: Vec<String>,
}

/// Prints a warning and remembers it for the cache entry of this build.
pub(crate) fn emit_warning(text: String) {
    eprint!("{}", text);
    if let Ok(mut w) = WARNINGS.lock() {
        w.push(text);
    }
}

fn printed() -> Vec<String> {
    WARNINGS.lock().map(|w| w.clone()).unwrap_or_default()
}

impl Extras {
    /// What this build has read and printed so far.
    pub(crate) fn of_this_build() -> Extras {
        Extras { deps: buildcache::inputs(), warnings: printed() }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.deps.is_empty() && self.warnings.is_empty()
    }

    pub(crate) fn lines(&self) -> String {
        let deps = self.deps.iter().map(|d| format!("{}\n", buildcache::input_line(d)));
        let warnings = self.warnings.iter().map(|w| format!("warn={}\n", buildcache::hex(w.as_bytes())));
        deps.chain(warnings).collect()
    }

    /// Takes one `dep=` or `warn=` line; `None` if it is neither or damaged.
    pub(crate) fn push_line(&mut self, key: &str, value: &str) -> Option<()> {
        match key {
            "dep" => self.deps.push(buildcache::parse_input(value)?),
            "warn" => self.warnings.push(String::from_utf8(buildcache::unhex(value)?).ok()?),
            _ => return None,
        }
        Some(())
    }

    /// Reads what `lines` wrote.
    pub(crate) fn parse(lines: &str) -> Option<Extras> {
        let mut extras = Extras::default();
        for line in lines.lines() {
            let (key, value) = line.split_once('=')?;
            extras.push_line(key, value)?;
        }
        Some(extras)
    }

    pub(crate) fn deps_hold(&self) -> bool {
        self.deps.iter().all(buildcache::input_holds)
    }

    /// Prints the stored warnings, except those this run has printed itself
    /// (the module resolver runs before a hit on the full key).
    pub(crate) fn replay(&self) {
        let mut seen = printed();
        for w in &self.warnings {
            match seen.iter().position(|s| s == w) {
                Some(i) => {
                    seen.swap_remove(i);
                }
                None => eprint!("{}", w),
            }
        }
    }
}

fn path(dir: &Path, digest: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{}.extras", digest))
}

/// Writes the file and returns its digest, which is also its name: an entry
/// can never meet the extras of another build.
pub(crate) fn store(dir: &Path, extras: &Extras) -> Option<String> {
    let body = format!("{}\n{}", MAGIC, extras.lines());
    let digest = digest_hex(body.as_bytes());
    buildcache::write_atomic(dir, &path(dir, &digest), body.as_bytes()).then_some(digest)
}

pub(crate) fn load(dir: &Path, digest: &str) -> Option<Extras> {
    let file = path(dir, digest);
    let body = std::fs::read_to_string(&file).ok()?;
    if digest_hex(body.as_bytes()) != digest {
        return None;
    }
    let extras = Extras::parse(body.strip_prefix(MAGIC)?.strip_prefix('\n')?)?;
    buildcache::touch(&file);
    Some(extras)
}
