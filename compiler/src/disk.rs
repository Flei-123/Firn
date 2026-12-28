// SPDX-License-Identifier: MPL-2.0
//! What a compilation asks the file system about paths. Each path is asked for once: the module
//! search wants the same ones again for every importing file.
//!
//! `cachemanifest.rs` writes the answers down; as long as they hold, the last result is valid.
//! A process that outlives one compilation (the language server) has to `forget` in between.

use crate::fx::HashMap;
use crate::keyhash::digest_hex;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    File { path: String, sha: String },
    Probe { path: String, exists: bool },
}

/// Marks the probes that ask for a regular file, not for any directory entry.
const FILE_PROBE: &str = "file:";

#[derive(Default)]
struct Known {
    seen: Vec<Seen>,
    probes: HashMap<String, bool>,
    real: HashMap<PathBuf, PathBuf>,
}

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

pub(crate) fn forget() {
    if let Ok(mut known) = KNOWN.lock() {
        *known = Known::default();
    }
}

pub(crate) fn seen() -> Vec<Seen> {
    KNOWN.lock().map(|k| k.seen.clone()).unwrap_or_default()
}

fn probe(path: String) -> bool {
    let Ok(mut known) = KNOWN.lock() else { return look(&path) };
    if let Some(answer) = known.probes.get(&path) {
        return *answer;
    }
    let exists = look(&path);
    known.probes.insert(path.clone(), exists);
    known.seen.push(Seen::Probe { path, exists });
    exists
}

/// Answers a probe as it is written down.
pub(crate) fn look(probe: &str) -> bool {
    match probe.strip_prefix(FILE_PROBE) {
        Some(path) => Path::new(path).is_file(),
        None => Path::new(probe).exists(),
    }
}

pub fn exists(p: &Path) -> bool {
    probe(p.display().to_string())
}

pub fn is_file(p: &Path) -> bool {
    probe(format!("{}{}", FILE_PROBE, p.display()))
}

pub fn read_source(p: &Path, text: &str) {
    let file = Seen::File { path: p.display().to_string(), sha: digest_hex(text.as_bytes()) };
    if let Ok(mut known) = KNOWN.lock() {
        known.seen.push(file);
    }
}

/// The path without links and `..`; `path` itself if there is no such file.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    let Ok(mut known) = KNOWN.lock() else { return real(path) };
    if let Some(answer) = known.real.get(path) {
        return answer.clone();
    }
    let answer = in_known_directory(path, &mut known.real).unwrap_or_else(|| real(path));
    known.real.insert(path.to_path_buf(), answer.clone());
    answer
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Most files share a few directories, and each part of a path costs a system call.
fn in_known_directory(path: &Path, known: &mut HashMap<PathBuf, PathBuf>) -> Option<PathBuf> {
    let directory = path.parent()?;
    let directory = if directory.as_os_str().is_empty() { Path::new(".") } else { directory };
    let real_directory = known.entry(directory.to_path_buf()).or_insert_with(|| real(directory));
    let file = real_directory.join(path.file_name()?);
    let is_link = std::fs::symlink_metadata(&file).ok()?.file_type().is_symlink();
    (!is_link).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("firn-disk-{}-{}", name, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_path_is_probed_once() {
        let file = directory("once").join("a.fi");
        assert!(!exists(&file));
        std::fs::write(&file, "x").unwrap();
        assert!(!exists(&file), "the first answer counts");
        let name = file.display().to_string();
        let times = seen().iter().filter(|s| matches!(s, Seen::Probe { path, .. } if *path == name)).count();
        assert_eq!(times, 1);
        assert!(look(&name));
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn canonical_is_what_the_system_says() {
        let dir = directory("real");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.fi"), "x").unwrap();
        std::os::unix::fs::symlink(dir.join("a.fi"), dir.join("link.fi")).unwrap();
        std::os::unix::fs::symlink(dir.join("sub"), dir.join("linked")).unwrap();
        for path in ["a.fi", "sub/../a.fi", "link.fi", "linked/../a.fi", "sub", "sub/..", ".", "linked", "none.fi"] {
            let path = dir.join(path);
            assert_eq!(canonical(&path), real(&path), "{}", path.display());
            assert_eq!(canonical(&path), real(&path), "{} again", path.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
