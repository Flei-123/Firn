// SPDX-License-Identifier: MPL-2.0
//! One file per build identity that holds all function entries of a program.
//!
//! One read and one write instead of thousands of small files, and entries no
//! build asked for drop out by themselves. Layout after the magic, per entry:
//! `payload length (u32) | checksum (u64) | key (16 bytes) | payload`; the
//! checksum covers key and payload, so a flipped bit anywhere is a miss.
//!
//! A build that changes little appends its few entries; the last entry of a
//! key counts. Once too much of the file is unused it is written anew.

use super::mapped::FileBytes;
use crate::buildcache;
use crate::fx::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const MAGIC: &[u8] = b"FIRNFN01\n";
const HEAD: usize = 4 + 8;
const KEY: usize = 16;
/// One part in so many of the file may be dead before it is written anew.
const DEAD_SHARE: usize = 4;

struct Old {
    /// Range of `key | payload` in `data`.
    start: usize,
    end: usize,
    sum: u64,
    used: AtomicBool,
}

pub(crate) struct Pack {
    dir: PathBuf,
    path: PathBuf,
    data: FileBytes,
    old: HashMap<u128, Old>,
    /// `false`: `data` ends in the middle of an entry.
    whole: bool,
    fresh: Mutex<HashMap<u128, Vec<u8>>>,
}

/// Index of the entries of `data`. Parsing stops at the first entry that does
/// not fit: the rest of a truncated file is simply a set of misses. The flag
/// says whether that happened.
fn index(data: &[u8]) -> (HashMap<u128, Old>, bool) {
    let mut old = HashMap::default();
    if !data.starts_with(MAGIC) {
        return (old, false);
    }
    let mut at = MAGIC.len();
    while let Some(head) = data.get(at..at + HEAD) {
        let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let mut sum = [0u8; 8];
        sum.copy_from_slice(&head[4..]);
        let start = at + HEAD;
        let Some(end) = start.checked_add(KEY + len).filter(|e| *e <= data.len()) else { break };
        let mut key = [0u8; KEY];
        key.copy_from_slice(&data[start..start + KEY]);
        let entry = Old { start, end, sum: u64::from_le_bytes(sum), used: AtomicBool::new(false) };
        old.insert(u128::from_le_bytes(key), entry);
        at = end;
    }
    (old, at == data.len())
}

fn append(out: &mut Vec<u8>, body: &[u8], sum: u64) {
    out.extend_from_slice(&((body.len() - KEY) as u32).to_le_bytes());
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(body);
}

impl Pack {
    pub(crate) fn load(dir: &Path, identity: &str) -> Pack {
        let path = buildcache::objects_dir(dir).join(format!("{}.fnp", identity));
        let data = FileBytes::open(&path);
        let (old, whole) = index(&data);
        Pack { dir: dir.to_path_buf(), path, data, old, whole, fresh: Mutex::new(HashMap::default()) }
    }

    pub(crate) fn get(&self, key: u128) -> Option<&[u8]> {
        let e = self.old.get(&key)?;
        let body = &self.data[e.start..e.end];
        if buildcache::fast_sum(body) != e.sum {
            return None;
        }
        e.used.store(true, Ordering::Relaxed);
        Some(&body[KEY..])
    }

    pub(crate) fn put(&self, key: u128, payload: Vec<u8>) {
        if let Ok(mut fresh) = self.fresh.lock() {
            fresh.insert(key, payload);
        }
    }

    /// Writes what this build used or added. Returns whether a file was written.
    pub(crate) fn save(&self) -> bool {
        let Ok(fresh) = self.fresh.lock() else { return false };
        let used: Vec<&Old> = self.old.values().filter(|e| e.used.load(Ordering::Relaxed)).collect();
        let live: usize = used.iter().map(|e| HEAD + e.end - e.start).sum();
        let mostly_live = (self.data.len() - live) * DEAD_SHARE <= self.data.len();
        if self.whole && mostly_live {
            if fresh.is_empty() {
                buildcache::touch(&self.path);
                return false;
            }
            if self.extend(&fresh) {
                return true;
            }
        }
        let mut out = MAGIC.to_vec();
        for e in used {
            append(&mut out, &self.data[e.start..e.end], e.sum);
        }
        append_fresh(&mut out, &fresh);
        // Parallel builds see a whole pack or the previous one.
        buildcache::write_atomic(&self.dir, &self.path, &out)
    }

    /// Appends in one write, so that entries of parallel builds do not mix.
    fn extend(&self, fresh: &HashMap<u128, Vec<u8>>) -> bool {
        let mut out = Vec::new();
        append_fresh(&mut out, fresh);
        let file = std::fs::OpenOptions::new().append(true).open(&self.path);
        file.and_then(|mut f| f.write_all(&out)).is_ok()
    }
}

fn append_fresh(out: &mut Vec<u8>, fresh: &HashMap<u128, Vec<u8>>) {
    let mut body = Vec::new();
    for (key, payload) in fresh {
        body.clear();
        body.extend_from_slice(&key.to_le_bytes());
        body.extend_from_slice(payload);
        append(out, &body, buildcache::fast_sum(&body));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("firn-fnpack-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn keeps_what_was_used_and_rejects_damage() {
        let dir = tmpdir("keep");
        let p = Pack::load(&dir, "id");
        p.put(1, b"one".to_vec());
        p.put(2, b"two".to_vec());
        assert!(p.save());

        let p = Pack::load(&dir, "id");
        assert_eq!(p.get(1), Some(&b"one"[..]));
        assert!(p.save());
        let p = Pack::load(&dir, "id");
        assert_eq!(p.get(2), None, "unused entry is dropped");
        assert_eq!(p.get(1), Some(&b"one"[..]));

        let file = buildcache::objects_dir(&dir).join("id.fnp");
        let good = std::fs::read(&file).unwrap();
        for i in MAGIC.len()..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 4;
            std::fs::write(&file, &bad).unwrap();
            assert_eq!(Pack::load(&dir, "id").get(1), None, "flipped byte {}", i);
        }
        std::fs::write(&file, &good[..good.len() - 1]).unwrap();
        assert_eq!(Pack::load(&dir, "id").get(1), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_change_is_appended_until_too_much_is_dead() {
        let dir = tmpdir("append");
        let p = Pack::load(&dir, "id");
        for key in 0..16u128 {
            p.put(key, vec![key as u8; 100]);
        }
        assert!(p.save());
        let file = buildcache::objects_dir(&dir).join("id.fnp");
        let size = || std::fs::metadata(&file).unwrap().len();
        let full = size();

        let build = |changed: u128, value: u8| {
            let p = Pack::load(&dir, "id");
            (0..16).filter(|k| *k != changed).for_each(|k| assert!(p.get(k).is_some()));
            p.put(changed, vec![value; 100]);
            assert!(p.save());
        };
        build(3, 77);
        assert!(size() > full, "appended");
        assert_eq!(Pack::load(&dir, "id").get(3), Some(&[77u8; 100][..]), "the last entry counts");
        (0..12).for_each(|k| build(3, k));
        assert!(size() < full * 3 / 2, "dead entries do not pile up: {} of {}", size(), full);

        let good = std::fs::read(&file).unwrap();
        std::fs::write(&file, &good[..good.len() - 1]).unwrap();
        build(5, 9);
        assert_eq!(Pack::load(&dir, "id").get(5), Some(&[9u8; 100][..]), "nothing goes behind a torn entry");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
