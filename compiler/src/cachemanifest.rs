// SPDX-License-Identifier: MPL-2.0
//! What the module search saw (`disk.rs`): every source file with its hash and every path
//! it probed. As long as all of that still holds, the last result is valid.
use crate::buildcache;
use crate::disk::{self, Seen};
use crate::filememo::FileMemo;
use crate::keyhash::digest_hex;
use std::path::{Path, PathBuf};

const MAGIC: &str = "FIRNRESOLVE2";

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

fn encode(key: &str, seen: &[Seen]) -> Vec<u8> {
    let mut body = String::new();
    body.push_str(&format!("key={}\n", key));
    for s in seen {
        match s {
            Seen::File { path, sha } => body.push_str(&format!("file {} {}\n", sha, escape(path))),
            Seen::Probe { path, exists } => body.push_str(&format!("probe {} {}\n", *exists as u8, escape(path))),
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

/// What became of a program since its last result.
pub enum Lookup {
    /// Nothing changed; the key of that result.
    Same(String),
    /// The same files at the same places, but some have another text: all of them with the
    /// digest they have now.
    Edited(Vec<Seen>),
    Unknown,
}

/// `None` if the file list can be another one now, else the input as it is today and whether
/// its text is the same.
fn as_of_now(s: &Seen, memo: &FileMemo) -> Option<(Seen, bool)> {
    match s {
        Seen::File { path, sha } => {
            let now = memo.digest(path)?;
            let is_same = now == *sha;
            Some((Seen::File { path: path.clone(), sha: now }, is_same))
        }
        Seen::Probe { path, exists } => (memo.exists(path) == *exists).then(|| (s.clone(), true)),
    }
}

fn manifest_path(dir: &Path, mkey: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{}.rm", mkey))
}

pub fn lookup(dir: &Path, mkey: &str, memo: &FileMemo) -> Lookup {
    let p = manifest_path(dir, mkey);
    let Some((key, before)) = std::fs::read(&p).ok().and_then(|b| decode(&b)) else { return Lookup::Unknown };
    // Thousands of files are read and hashed here on every run, so on several threads.
    let now: Option<Vec<(Seen, bool)>> = crate::parfn::map_slice(&before, |s| as_of_now(s, memo)).into_iter().collect();
    let Some(now) = now else { return Lookup::Unknown };
    buildcache::touch(&p);
    if now.iter().all(|(_, is_same)| *is_same) {
        Lookup::Same(key)
    } else {
        Lookup::Edited(now.into_iter().map(|(seen, _)| seen).collect())
    }
}

pub fn store(dir: &Path, mkey: &str, key: &str) -> bool {
    store_seen(dir, mkey, key, &disk::seen())
}

pub(crate) fn store_seen(dir: &Path, mkey: &str, key: &str, seen: &[Seen]) -> bool {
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
        assert!(store_seen(&d, "m1", "keyA", &seen));
        let is_same = || matches!(lookup(&d, "m1", &FileMemo::default()), Lookup::Same(key) if key == "keyA");
        assert!(is_same());
        std::fs::write(&ghost, "x").unwrap();
        assert!(matches!(lookup(&d, "m1", &FileMemo::default()), Lookup::Unknown));
        std::fs::remove_file(&ghost).unwrap();
        assert!(is_same());
        std::fs::write(&f, "two").unwrap();
        let Lookup::Edited(seen) = lookup(&d, "m1", &FileMemo::default()) else { panic!("the text differs") };
        assert!(matches!(&seen[0], Seen::File { sha, .. } if *sha == digest_hex(b"two")));
        std::fs::remove_file(&f).unwrap();
        assert!(matches!(lookup(&d, "m1", &FileMemo::default()), Lookup::Unknown));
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
    fn damaged_manifest_is_a_miss() {
        let d = tmpdir();
        let f = d.join("b.fi");
        std::fs::write(&f, "q").unwrap();
        let seen = vec![Seen::File { path: f.display().to_string(), sha: digest_hex(b"q") }];
        assert!(store_seen(&d, "m2", "keyB", &seen));
        let p = manifest_path(&d, "m2");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 3] ^= 1;
        std::fs::write(&p, &b).unwrap();
        assert!(matches!(lookup(&d, "m2", &FileMemo::default()), Lookup::Unknown));
        let _ = std::fs::remove_dir_all(&d);
    }
}
