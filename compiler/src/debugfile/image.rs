// SPDX-License-Identifier: MPL-2.0
//! Just enough of ELF64 little endian to read the octets between two symbols
//! of a program the linker has just written.

const SHT_SYMTAB: u32 = 2;
const SECTION_HEADER: usize = 64;
const SYMBOL: usize = 24;

fn int(data: &[u8], at: usize, len: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(len)?)?;
    Some(bytes.iter().rev().fold(0, |v, &b| (v << 8) | u64::from(b)))
}

struct Section {
    kind: u32,
    address: u64,
    offset: u64,
    size: u64,
    link: u32,
}

fn section(data: &[u8], index: usize) -> Option<Section> {
    let at = int(data, 0x28, 8)? as usize + index * SECTION_HEADER;
    Some(Section {
        kind: int(data, at + 4, 4)? as u32,
        address: int(data, at + 16, 8)?,
        offset: int(data, at + 24, 8)?,
        size: int(data, at + 32, 8)?,
        link: int(data, at + 40, 4)? as u32,
    })
}

/// The address and section index of the symbol `name`.
fn symbol(data: &[u8], name: &str) -> Option<(u64, usize)> {
    let count = int(data, 0x3c, 2)? as usize;
    let table = (0..count).filter_map(|i| section(data, i)).find(|s| s.kind == SHT_SYMTAB)?;
    let strings = section(data, table.link as usize)?;
    let wanted = [name.as_bytes(), b"\0"].concat();
    (0..table.size as usize / SYMBOL).find_map(|i| {
        let at = table.offset as usize + i * SYMBOL;
        let text = strings.offset as usize + int(data, at, 4)? as usize;
        if data.get(text..text + wanted.len())? != wanted.as_slice() {
            return None;
        }
        Some((int(data, at + 8, 8)?, int(data, at + 6, 2)? as usize))
    })
}

/// The octets from symbol `begin` up to symbol `end` of the same section.
pub(super) fn between<'a>(data: &'a [u8], begin: &str, end: &str) -> Option<&'a [u8]> {
    let (from, index) = symbol(data, begin)?;
    let (to, _) = symbol(data, end)?;
    let home = section(data, index)?;
    let start = from.checked_sub(home.address)? + home.offset;
    let len = to.checked_sub(from)?;
    data.get(start as usize..(start + len) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_elf_image_yields_nothing() {
        assert_eq!(between(b"", "a", "b"), None);
        assert_eq!(between(&[0u8; 200], "a", "b"), None);
    }
}
