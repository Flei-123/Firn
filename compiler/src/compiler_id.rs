// SPDX-License-Identifier: MPL-2.0
//! What tells this compiler apart from every other one: part of each cache key.
//!
//! The linker writes a digest of the whole binary into it (the build id), and to read that
//! takes three system calls. Without one the binary, over ten megabytes, is digested here.

use crate::keyhash::digest_hex;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

const MAGIC_64_BIT_LITTLE_ENDIAN: &[u8] = b"\x7fELF\x02\x01";
const PROGRAM_HEADER: usize = 56;
const PT_NOTE: u32 = 4;
const NT_GNU_BUILD_ID: u32 = 3;
/// The header and the table behind it; both stand at the start of what our linkers write.
const START: usize = 4096;

pub(crate) fn get() -> Option<&'static str> {
    static ID: LazyLock<Option<String>> = LazyLock::new(|| {
        let exe = std::env::current_exe().ok()?;
        build_id(&exe).or_else(|| Some(digest_hex(&std::fs::read(&exe).ok()?)))
    });
    ID.as_deref()
}

fn build_id(exe: &Path) -> Option<String> {
    let mut file = File::open(exe).ok()?;
    let start = read_at(&mut file, 0, START)?;
    if !start.starts_with(MAGIC_64_BIT_LITTLE_ENDIAN) {
        return None;
    }
    let table = number(&start, 0x20, 8)?;
    let count = number(&start, 0x38, 2)?;
    (0..count).find_map(|i| {
        let entry = table + i * PROGRAM_HEADER;
        if number(&start, entry, 4)? != PT_NOTE as usize {
            return None;
        }
        let notes = read_at(&mut file, number(&start, entry + 8, 8)? as u64, number(&start, entry + 32, 8)?.min(START))?;
        id_in(&notes)
    })
}

/// Notes: size of the name, size of the content, kind, name, content; both texts padded to four.
fn id_in(notes: &[u8]) -> Option<String> {
    let mut at = 0;
    loop {
        let (name, content) = (number(notes, at, 4)?, number(notes, at + 4, 4)?);
        let kind = number(notes, at + 8, 4)?;
        let content_at = at + 12 + name.next_multiple_of(4);
        if kind == NT_GNU_BUILD_ID as usize && notes.get(at + 12..at + 16)? == b"GNU\0" {
            let id = notes.get(content_at..content_at + content)?;
            return Some(id.iter().map(|b| format!("{b:02x}")).collect());
        }
        at = content_at + content.next_multiple_of(4);
    }
}

fn read_at(file: &mut File, at: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut out = Vec::with_capacity(len);
    file.take(len as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

fn number(bytes: &[u8], at: usize, len: usize) -> Option<usize> {
    let mut word = [0u8; 8];
    word[..len].copy_from_slice(bytes.get(at..at.checked_add(len)?)?);
    usize::try_from(u64::from_le_bytes(word)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_found_behind_other_notes() {
        let note = |kind: u32, content: &[u8]| {
            let mut n = Vec::new();
            for word in [4, content.len() as u32, kind] {
                n.extend_from_slice(&word.to_le_bytes());
            }
            n.extend_from_slice(b"GNU\0");
            n.extend_from_slice(content);
            n.resize(n.len().next_multiple_of(4), 0);
            n
        };
        let notes = [note(1, b"abi!!"), note(3, &[0xab, 0x01])].concat();
        assert_eq!(id_in(&notes).as_deref(), Some("ab01"));
        assert_eq!(id_in(&notes[..notes.len() - 4]), None);
        assert_eq!(id_in(&note(1, b"x")), None);
    }

    #[test]
    fn this_binary_has_an_id() {
        assert!(get().is_some_and(|id| id.len() >= 16));
        assert_eq!(build_id(Path::new("/proc/self/status")), None);
    }
}
