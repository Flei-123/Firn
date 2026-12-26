// SPDX-License-Identifier: MPL-2.0
//! The remembered "all fine" of a check. Its key is the one of a build (flags,
//! compiler, manifests, sources); what else it read and the warnings it printed
//! travel inside, so a hit is indistinguishable from a fresh run. A failed
//! check is never stored: its file list can be incomplete.

use std::path::{Path, PathBuf};

use crate::buildcache;
use crate::cacheextras::Extras;

const MAGIC: &str = "FIRNCHECK1";

fn entry(dir: &Path, key: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{}.check", key))
}

/// True if this exact input passed before; prints the warnings of that run.
pub fn replay(dir: &Path, key: &str) -> bool {
    let path = entry(dir, key);
    match std::fs::read_to_string(&path).ok().and_then(|t| parse(&t)) {
        Some(extras) if extras.deps_hold() => {
            buildcache::touch(&path);
            extras.replay();
            true
        }
        _ => false,
    }
}

pub fn store(dir: &Path, key: &str) -> bool {
    let text = format!("{}\n{}", MAGIC, Extras::of_this_build().lines());
    buildcache::write_atomic(dir, &entry(dir, key), text.as_bytes())
}

fn parse(text: &str) -> Option<Extras> {
    // A torn file must not pass as a shorter one: every line ends in '\n'.
    let body = text.strip_prefix(MAGIC)?.strip_prefix('\n')?;
    if !body.is_empty() && !body.ends_with('\n') {
        return None;
    }
    let mut extras = Extras::default();
    for line in body.lines() {
        let (key, value) = line.split_once('=')?;
        extras.push_line(key, value)?;
    }
    Some(extras)
}
