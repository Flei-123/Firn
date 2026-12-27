// SPDX-License-Identifier: MPL-2.0
//! What the module search saw: every source file with its hash and every path
//! it probed. As long as all of that still holds, the last result is valid.
use crate::buildcache;
use crate::fx::HashMap;
use crate::keyhash::digest_hex;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const MAGIC: &str = "FIRNRESOLVE2";

/// Marks the probes that ask for a regular file, not for any directory entry.
const FILE_PROBE: &str = "file:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    File { path: String, sha: String },
    Probe { path: String, exists: bool },
}

#[derive(Default)]
struct Record {
    seen: Vec<Seen>,
    /// The search asks for the same path once per importing file: the first answer counts.
    probes: HashMap<String, bool>,
}

static RECORD: LazyLock<Mutex<Record>> = LazyLock::new(Mutex::default);

fn probe(path: String, look: impl FnOnce() -> bool) -> bool {
    let Ok(mut record) = RECORD.lock() else { return look() };
    if let Some(known) = record.probes.get(&path) {
        return *known;
    }
    let exists = look();
    record.probes.insert(path.clone(), exists);
    record.seen.push(Seen::Probe { path, exists });
    exists
}

pub fn exists(p: &Path) -> bool {
    probe(p.display().to_string(), || p.exists())
}

pub fn is_file(p: &Path) -> bool {
    probe(format!("{}{}", FILE_PROBE, p.display()), || p.is_file())
}

pub fn read_source(p: &Path, text: &str) {
    let file = Seen::File { path: p.display().to_string(), sha: digest_hex(text.as_bytes()) };
    if let Ok(mut record) = RECORD.lock() {
        record.seen.push(file);
    }
}

fn recorded() -> Vec<Seen> {
    RECORD.lock().map(|r| r.seen.clone()).unwrap_or_default()
}

/// A path is the rest of its line, so a line break inside it has to go.
fn escape(path: &str) -> String {
    path.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
        } else if chars.next() == Some('n') {
            out.push('\n');
        } else {
            out.push('\\');
        }
    }
    out
}

fn encode(key: &str, seen: Vec<Seen>) -> Vec<u8> {
    let mut body = String::new();
    body.push_str(&format!("key={}\n", key));
    for s in seen {
        match s {
            Seen::File { path, sha } => body.push_str(&format!("file {} {}\n", sha, escape(&path))),
            Seen::Probe { path, exists } => body.push_str(&format!("probe {} {}\n", exists as u8, escape(&path))),
        }
    }
    format!("{}\nsum={}\n---\n{}", MAGIC, digest_hex(body.as_bytes()), body).into_bytes()
}

fn decode(bytes: &[u8]) -> Option<(String, Vec<Seen>)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (head, body) = text.split_once("\n---\n")?;
    let mut hl = head.lines();
    if hl.next()? != MAGIC {
        return None;
    }
    let sum = hl.next()?.strip_prefix("sum=")?;
    if digest_hex(body.as_bytes()) != sum {
        return None;
    }
    let mut lines = body.lines();
    let key = lines.next()?.strip_prefix("key=")?.to_string();
    let mut seen = Vec::new();
    for l in lines {
        let (kind, rest) = l.split_once(' ')?;
        let (value, path) = rest.split_once(' ')?;
        let path = unescape(path);
        match kind {
            "file" => seen.push(Seen::File { path, sha: value.to_string() }),
            "probe" => seen.push(Seen::Probe { path, exists: value == "1" }),
            _ => return None,
        }
    }
    Some((key, seen))
}

fn holds(s: &Seen) -> bool {
    match s {
        Seen::File { path, sha } => match std::fs::read(path) {
            Ok(b) => digest_hex(&b) == *sha,
            Err(_) => false,
        },
        Seen::Probe { path, exists } => match path.strip_prefix(FILE_PROBE) {
            Some(p) => PathBuf::from(p).is_file() == *exists,
            None => PathBuf::from(path).exists() == *exists,
        },
    }
}

fn manifest_path(dir: &Path, mkey: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{}.rm", mkey))
}

pub fn lookup(dir: &Path, mkey: &str) -> Option<String> {
    let p = manifest_path(dir, mkey);
    let (key, seen) = decode(&std::fs::read(&p).ok()?)?;
    if !seen.iter().all(holds) {
        return None;
    }
    buildcache::touch(&p);
    Some(key)
}

pub fn store(dir: &Path, mkey: &str, key: &str) -> bool {
    store_seen(dir, mkey, key, recorded())
}

fn store_seen(dir: &Path, mkey: &str, key: &str, seen: Vec<Seen>) -> bool {
    buildcache::write_atomic(dir, &manifest_path(dir, mkey), &encode(key, seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir() -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = std::env::temp_dir().join(format!("firn-rm-{}-{}", std::process::id(), n));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn manifest_is_valid_until_an_input_or_probe_changes() {
        let d = tmpdir();
        let f = d.join("a.fi");
        let ghost = d.join("ghost.fi");
        std::fs::write(&f, "one").unwrap();
        let seen = vec![
            Seen::File { path: f.display().to_string(), sha: digest_hex(b"one") },
            Seen::Probe { path: ghost.display().to_string(), exists: false },
        ];
        assert!(store_seen(&d, "m1", "keyA", seen));
        assert_eq!(lookup(&d, "m1").as_deref(), Some("keyA"));
        std::fs::write(&ghost, "x").unwrap();
        assert!(lookup(&d, "m1").is_none());
        std::fs::remove_file(&ghost).unwrap();
        assert_eq!(lookup(&d, "m1").as_deref(), Some("keyA"));
        std::fs::write(&f, "two").unwrap();
        assert!(lookup(&d, "m1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unusual_paths_come_back_unchanged() {
        for path in ["a b/c.fi", "back\\slash", "line\nbreak", "\\n", "x\\\n"] {
            assert_eq!(unescape(&escape(path)), path);
            assert!(!escape(path).contains('\n'));
        }
    }

    #[test]
    fn a_path_is_probed_once() {
        let mut calls = 0;
        for _ in 0..3 {
            let mut look = || {
                calls += 1;
                true
            };
            assert!(probe("only once".to_string(), &mut look));
        }
        assert_eq!(calls, 1);
        let times = recorded().iter().filter(|s| matches!(s, Seen::Probe { path, .. } if path == "only once")).count();
        assert_eq!(times, 1);
    }

    #[test]
    fn damaged_manifest_is_a_miss() {
        let d = tmpdir();
        let f = d.join("b.fi");
        std::fs::write(&f, "q").unwrap();
        let seen = vec![Seen::File { path: f.display().to_string(), sha: digest_hex(b"q") }];
        assert!(store_seen(&d, "m2", "keyB", seen));
        let p = manifest_path(&d, "m2");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 3] ^= 1;
        std::fs::write(&p, &b).unwrap();
        assert!(lookup(&d, "m2").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
