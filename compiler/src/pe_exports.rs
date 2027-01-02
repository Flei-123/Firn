// SPDX-License-Identifier: MPL-2.0
//! The export directory (`.edata`) of a DLL written by `pe_image.rs`:
//! what `GetProcAddress` and the loader read to find `#[export_c]` functions.

/// Size of `IMAGE_EXPORT_DIRECTORY`.
const DIRECTORY_SIZE: usize = 40;
/// Ordinals start at 1, as `ld` numbers them.
const ORDINAL_BASE: u32 = 1;

/// The section contents when it is loaded at `rva`. `exports` holds each
/// exported name with the RVA of its code.
pub fn section(dll_name: &str, exports: &[(&str, u64)], rva: u64) -> Vec<u8> {
    let mut sorted = exports.to_vec();
    // The loader searches the name table binarily, by octets.
    sorted.sort_unstable_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let count = sorted.len();
    let addresses_at = DIRECTORY_SIZE;
    let names_at = addresses_at + 4 * count;
    let ordinals_at = names_at + 4 * count;
    let mut strings_at = ordinals_at + 2 * count;

    let mut strings = Vec::new();
    let mut place = |text: &str| {
        let at = rva + strings_at as u64;
        strings.extend_from_slice(text.as_bytes());
        strings.push(0);
        strings_at += text.len() + 1;
        at as u32
    };
    let dll_name_rva = place(dll_name);
    let name_rvas: Vec<u32> = sorted.iter().map(|(name, _)| place(name)).collect();

    let mut out = Vec::new();
    let header = [
        0, // characteristics
        0, // time stamp: none, the same source gives the same file
        0, // version
        dll_name_rva,
        ORDINAL_BASE,
        count as u32,
        count as u32,
        (rva as usize + addresses_at) as u32,
        (rva as usize + names_at) as u32,
        (rva as usize + ordinals_at) as u32,
    ];
    for v in header {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for (_, code) in &sorted {
        out.extend_from_slice(&(*code as u32).to_le_bytes());
    }
    for name in name_rvas {
        out.extend_from_slice(&name.to_le_bytes());
    }
    for index in 0..count {
        out.extend_from_slice(&(index as u16).to_le_bytes());
    }
    out.extend_from_slice(&strings);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    }

    fn text(bytes: &[u8], at: usize) -> &str {
        let end = at + bytes[at..].iter().position(|b| *b == 0).unwrap();
        std::str::from_utf8(&bytes[at..end]).unwrap()
    }

    #[test]
    fn names_are_sorted_and_point_at_their_own_code() {
        let base = 0x3000;
        let out = section("x.dll", &[("zeta", 0x1100), ("alpha", 0x1200)], base);
        let at = |field: usize| word(&out, field) as usize - base as usize;
        assert_eq!(text(&out, at(12)), "x.dll");
        assert_eq!(word(&out, 24), 2, "names");
        let (addresses, names) = (at(28), at(32));
        assert_eq!(text(&out, word(&out, names) as usize - base as usize), "alpha");
        assert_eq!(word(&out, addresses), 0x1200);
        assert_eq!(word(&out, addresses + 4), 0x1100);
    }
}
