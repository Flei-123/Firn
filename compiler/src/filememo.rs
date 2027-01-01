// SPDX-License-Identifier: MPL-2.0
//! What the disk answered about sources and probed paths, so that programs checked in one go
//! ask about a shared file once. Only valid while nothing runs that could write a source:
//! clear it after starting a program.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::disk;
use crate::keyhash::digest_hex;

#[derive(Default)]
pub(crate) struct FileMemo {
    digests: Mutex<HashMap<String, Option<String>>>,
    probes: Mutex<HashMap<String, bool>>,
}

impl FileMemo {
    /// Digest of the file as it is now, `None` if it cannot be read.
    pub(crate) fn digest(&self, path: &str) -> Option<String> {
        recall(&self.digests, path, || std::fs::read(path).ok().map(|bytes| digest_hex(&bytes)))
    }

    /// `disk::look`, remembered.
    pub(crate) fn exists(&self, probe: &str) -> bool {
        recall(&self.probes, probe, || disk::look(probe))
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut map) = self.digests.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.probes.lock() {
            map.clear();
        }
    }
}

// The lock is not held while the disk is asked: the callers are threads that want to overlap.
fn recall<T: Clone>(map: &Mutex<HashMap<String, T>>, key: &str, ask: impl FnOnce() -> T) -> T {
    if let Some(known) = map.lock().ok().and_then(|m| m.get(key).cloned()) {
        return known;
    }
    let answer = ask();
    if let Ok(mut m) = map.lock() {
        m.insert(key.to_string(), answer.clone());
    }
    answer
}
