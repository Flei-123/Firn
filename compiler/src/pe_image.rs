// SPDX-License-Identifier: MPL-2.0
//! `x86_64-windows` executables and DLLs without `as` and `ld`: the integrated
//! encoder (`asm_x86.rs`) and a PE32+ image written straight from it.
//! A Firn program is ONE translation unit with its own import table
//! (`win.rs::idata_asm`), so there is nothing a linker would have to merge.
//! Debug sections are dropped.

use crate::pe_exports;
use crate::asm_x86::{self, Assembled, R_RVA, R_X86_64_64, R_X86_64_PC32, R_X86_64_PLT32};

/// What `ld` uses for a 64-bit console or window program.
const IMAGE_BASE: u64 = 0x1_4000_0000;
const SECTION_ALIGN: u64 = 0x1000;
const FILE_ALIGN: u64 = 0x200;
const HEADERS_SIZE: u64 = 0x400;
const OPTIONAL_HEADER_SIZE: u16 = 240;
/// Executable, large addresses, line numbers and local symbols stripped.
const FILE_CHARACTERISTICS: u16 = 0x22E;
const FILE_IS_DLL: u16 = 0x2000;
/// High entropy ASLR, relocatable, NX compatible, terminal server aware.
const DLL_CHARACTERISTICS: u16 = 0x8160;
const STACK_RESERVE: u64 = 0x20_0000;
const HEAP_RESERVE: u64 = 0x10_0000;
/// One import descriptor; an all-zero one ends the list.
const IMPORT_DESCRIPTOR: usize = 20;
/// Base relocation type: add the load delta to a 64-bit field.
const REL_DIR64: u16 = 10;

const CODE: u32 = 0x6000_0020;
const DATA: u32 = 0xC000_0040;
const READ_ONLY: u32 = 0x4000_0040;
const BSS: u32 = 0xC000_0080;
const DISCARDABLE: u32 = 0x4200_0040;

/// What the assembled text becomes.
pub enum ImageKind<'a> {
    Program { window: bool },
    Dll { name: &'a str, exports: &'a [String] },
}

impl ImageKind<'_> {
    fn entry_symbol(&self) -> &'static str {
        match self {
            ImageKind::Program { .. } => "_start",
            ImageKind::Dll { .. } => crate::win::DLL_ENTRY,
        }
    }

    /// IMAGE_SUBSYSTEM_WINDOWS_GUI / _CUI; `ld` marks a DLL as GUI.
    fn subsystem(&self) -> u16 {
        match self {
            ImageKind::Program { window: false } => 3,
            _ => 2,
        }
    }
}

struct ImageSection {
    name: &'static str,
    flags: u32,
    rva: u64,
    /// Octets in the file; empty for `.bss`.
    bytes: Vec<u8>,
    size: u64,
}

/// Where each section of the assembler ended up.
struct Layout {
    sections: Vec<ImageSection>,
    /// RVA per assembler section number; `None` = not part of the image.
    base: Vec<Option<u64>>,
    import: (u64, u64),
    addresses: (u64, u64),
    end: u64,
}

fn align(v: u64, to: u64) -> u64 {
    v.div_ceil(to.max(1)) * to.max(1)
}

impl Layout {
    fn new(sections: usize) -> Layout {
        Layout { sections: Vec::new(), base: vec![None; sections], import: (0, 0), addresses: (0, 0), end: SECTION_ALIGN }
    }

    fn push(&mut self, name: &'static str, flags: u32, bytes: Vec<u8>, size: u64) {
        if size > 0 {
            self.sections.push(ImageSection { name, flags, rva: self.end, bytes, size });
            self.end = align(self.end + size, SECTION_ALIGN);
        }
    }

    fn plain(&mut self, a: &Assembled, sec: usize, name: &'static str, flags: u32) {
        let bytes = a.sections[sec].bytes.clone();
        let size = bytes.len() as u64;
        self.base[sec] = Some(self.end);
        let in_file = if flags == BSS { Vec::new() } else { bytes };
        self.push(name, flags, in_file, size);
    }

    /// `.idata$2` to `$7` one behind the other, as the linker script of `ld` orders them.
    fn imports(&mut self, a: &Assembled) {
        let start = self.end;
        let mut bytes = Vec::new();
        for (k, sec) in asm_x86::SEC_IDATA.into_iter().enumerate() {
            let at = align(bytes.len() as u64, a.sections[sec].align);
            bytes.resize(at as usize, 0);
            self.base[sec] = Some(start + at);
            let size = a.sections[sec].bytes.len() as u64;
            bytes.extend_from_slice(&a.sections[sec].bytes);
            if k == 0 && size > 0 {
                bytes.resize(bytes.len() + IMPORT_DESCRIPTOR, 0);
                self.import = (start + at, size + IMPORT_DESCRIPTOR as u64);
            }
            if k == 2 {
                self.addresses = (start + at, size);
            }
        }
        let size = bytes.len() as u64;
        self.push(".idata", DATA, bytes, size);
    }
}

fn layout(a: &Assembled) -> Layout {
    let mut l = Layout::new(a.sections.len());
    l.plain(a, asm_x86::SEC_TEXT, ".text", CODE);
    l.plain(a, asm_x86::SEC_DATA, ".data", DATA);
    l.plain(a, asm_x86::SEC_RODATA, ".rdata", READ_ONLY);
    l.imports(a);
    l.plain(a, asm_x86::SEC_BSS, ".bss", BSS);
    l
}

fn symbol_rva(a: &Assembled, l: &Layout, sym: usize) -> Result<u64, String> {
    let s = &a.symbols[sym];
    let base = s.section.and_then(|sec| l.base[sec]);
    base.map(|b| b + s.value).ok_or_else(|| format!("undefined symbol '{}'", s.name))
}

/// Patches every field and answers the RVAs that hold absolute addresses.
fn relocate(a: &Assembled, l: &mut Layout) -> Result<Vec<u64>, String> {
    let mut absolute = Vec::new();
    for (sec, section) in a.sections.iter().enumerate() {
        let Some(base) = l.base[sec] else {
            continue;
        };
        for r in &section.relocs {
            let target = symbol_rva(a, l, r.sym)? as i64 + r.addend;
            let place = base + r.offset;
            let (value, width) = match r.kind {
                R_X86_64_PC32 | R_X86_64_PLT32 => (target - place as i64, 4),
                R_RVA => (target, 4),
                R_X86_64_64 => {
                    absolute.push(place);
                    (IMAGE_BASE as i64 + target, 8)
                }
                other => return Err(format!("relocation type {} does not fit a PE image", other)),
            };
            patch(l, place, value, width)?;
        }
    }
    absolute.sort_unstable();
    Ok(absolute)
}

fn patch(l: &mut Layout, place: u64, value: i64, width: usize) -> Result<(), String> {
    let found = l.sections.iter_mut().find(|s| place >= s.rva && place + width as u64 <= s.rva + s.bytes.len() as u64);
    let section = found.ok_or_else(|| format!("relocation outside the image at {:#x}", place))?;
    let at = (place - section.rva) as usize;
    section.bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
    Ok(())
}

/// The `.reloc` blocks: one per page, entries padded to four octets.
fn base_relocations(absolute: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    for page in absolute.chunk_by(|a, b| a / SECTION_ALIGN == b / SECTION_ALIGN) {
        let size = align(8 + 2 * page.len() as u64, 4);
        out.extend_from_slice(&((page[0] / SECTION_ALIGN * SECTION_ALIGN) as u32).to_le_bytes());
        out.extend_from_slice(&(size as u32).to_le_bytes());
        for rva in page {
            let entry = (REL_DIR64 << 12) | (rva % SECTION_ALIGN) as u16;
            out.extend_from_slice(&entry.to_le_bytes());
        }
        if page.len() % 2 == 1 {
            out.extend_from_slice(&[0, 0]);
        }
    }
    out
}

struct Out(Vec<u8>);

impl Out {
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u64) {
        self.0.extend_from_slice(&(v as u32).to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn pad(&mut self, to: u64) {
        self.0.resize(align(self.0.len() as u64, to) as usize, 0);
    }
}

fn file_header(o: &mut Out, sections: usize, characteristics: u16) {
    // DOS header: the magic and, at 0x3C, the offset of the PE header.
    o.0.extend_from_slice(b"MZ");
    o.0.resize(0x3C, 0);
    o.u32(0x40);
    o.0.extend_from_slice(b"PE\0\0");
    o.u16(0x8664);
    o.u16(sections as u16);
    o.0.extend_from_slice(&[0; 12]);
    o.u16(OPTIONAL_HEADER_SIZE);
    o.u16(characteristics);
}

fn optional_header(o: &mut Out, l: &Layout, entry: u64, subsystem: u16, export: (u64, u64), reloc: (u64, u64)) {
    let size_of = |flags: u32| -> u64 {
        l.sections.iter().filter(|s| s.flags == flags).map(|s| align(s.size, FILE_ALIGN)).sum()
    };
    o.u16(0x20B); // PE32+
    o.u16(0);
    o.u32(size_of(CODE));
    o.u32(size_of(DATA) + size_of(READ_ONLY) + size_of(DISCARDABLE));
    o.u32(size_of(BSS));
    o.u32(entry);
    o.u32(l.sections.first().map(|s| s.rva).unwrap_or(SECTION_ALIGN));
    o.u64(IMAGE_BASE);
    o.u32(SECTION_ALIGN);
    o.u32(FILE_ALIGN);
    for v in [4, 0, 0, 0, 5, 2] {
        o.u16(v); // OS, image and subsystem version
    }
    o.u32(0);
    o.u32(l.end);
    o.u32(HEADERS_SIZE);
    o.u32(0); // checksum: only drivers need it
    o.u16(subsystem);
    o.u16(DLL_CHARACTERISTICS);
    for v in [STACK_RESERVE, SECTION_ALIGN, HEAP_RESERVE, SECTION_ALIGN] {
        o.u64(v);
    }
    o.u32(0);
    o.u32(16);
    for directory in 0..16 {
        let (rva, size) = match directory {
            0 => export,
            1 => l.import,
            5 => reloc,
            12 => l.addresses,
            _ => (0, 0),
        };
        o.u32(rva);
        o.u32(size);
    }
}

fn section_table(o: &mut Out, l: &Layout) {
    let mut file_at = HEADERS_SIZE;
    for s in &l.sections {
        let mut name = [0u8; 8];
        name[..s.name.len()].copy_from_slice(s.name.as_bytes());
        o.0.extend_from_slice(&name);
        o.u32(s.size);
        o.u32(s.rva);
        let raw = align(s.bytes.len() as u64, FILE_ALIGN);
        o.u32(raw);
        o.u32(if raw == 0 { 0 } else { file_at });
        o.0.extend_from_slice(&[0; 12]);
        o.u32(s.flags as u64);
        file_at += raw;
    }
}

fn find_symbol(a: &Assembled, l: &Layout, name: &str) -> Result<u64, String> {
    let found = a.symbols.iter().position(|s| s.name == name);
    symbol_rva(a, l, found.ok_or_else(|| format!("no '{}'", name))?)
}

/// Appends `.edata` for a DLL; answers its data directory.
fn export_directory(a: &Assembled, l: &mut Layout, kind: &ImageKind) -> Result<(u64, u64), String> {
    let ImageKind::Dll { name, exports } = kind else {
        return Ok((0, 0));
    };
    let mut named = Vec::with_capacity(exports.len());
    for export in exports.iter() {
        named.push((export.as_str(), find_symbol(a, l, export)?));
    }
    let rva = l.end;
    let bytes = pe_exports::section(name, &named, rva);
    let size = bytes.len() as u64;
    l.push(".edata", READ_ONLY, bytes, size);
    Ok((rva, size))
}

/// Assembler text in, the octets of the `.exe` or `.dll` out.
pub fn image(text: &str, kind: &ImageKind) -> Result<Vec<u8>, String> {
    let a = asm_x86::assemble(text)?;
    let mut l = layout(&a);
    let absolute = relocate(&a, &mut l)?;
    let entry = find_symbol(&a, &l, kind.entry_symbol())?;
    let export = export_directory(&a, &mut l, kind)?;
    let blocks = base_relocations(&absolute);
    let reloc = (l.end, blocks.len() as u64);
    l.push(".reloc", DISCARDABLE, blocks, reloc.1);
    let reloc = if reloc.1 == 0 { (0, 0) } else { reloc };

    let dll = matches!(kind, ImageKind::Dll { .. });
    let mut o = Out(Vec::new());
    let characteristics = if dll { FILE_CHARACTERISTICS | FILE_IS_DLL } else { FILE_CHARACTERISTICS };
    file_header(&mut o, l.sections.len(), characteristics);
    optional_header(&mut o, &l, entry, kind.subsystem(), export, reloc);
    section_table(&mut o, &l);
    o.pad(HEADERS_SIZE);
    for s in &l.sections {
        o.0.extend_from_slice(&s.bytes);
        o.pad(FILE_ALIGN);
    }
    Ok(o.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONSOLE: ImageKind = ImageKind::Program { window: false };

    const PROGRAM: &str = ".intel_syntax noprefix\n.globl _start\n.text\n_start:\n    call qword ptr [rip + slot]\n    ret\n.section .data\npointer:\n    .quad _start\n.section .idata$2\n    .rva table\n    .long 0\n    .long 0\n    .rva dll\n    .rva slot\n.section .idata$4\ntable:\n    .rva name\n    .long 0\n    .quad 0\n.section .idata$5\nslot:\n    .rva name\n    .long 0\n    .quad 0\n.section .idata$6\nname:\n    .short 0\n    .asciz \"ExitProcess\"\n.section .idata$7\ndll:\n    .asciz \"KERNEL32.dll\"\n";

    fn word(image: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]])
    }

    #[test]
    fn a_program_becomes_an_image_with_imports_and_relocations() {
        let exe = image(PROGRAM, &CONSOLE).expect("image");
        assert_eq!(&exe[..2], b"MZ");
        assert_eq!(&exe[0x40..0x44], b"PE\0\0");
        let optional = 0x40 + 24;
        assert_eq!(word(&exe, optional + 16), 0x1000, "entry");
        let directory = |k: usize| (word(&exe, optional + 112 + 8 * k), word(&exe, optional + 116 + 8 * k));
        assert_eq!(directory(1).1, 40, "one descriptor and the terminator");
        assert_eq!(directory(5).1, 12, "one absolute pointer");
        assert_eq!(directory(12).1, 16);
    }

    #[test]
    fn a_dll_carries_its_exports() {
        let text = ".intel_syntax noprefix\n.globl __firn_dll_entry\n.text\n__firn_dll_entry:\n    ret\n.globl answer\nanswer:\n    ret\n";
        let exports = [String::from("answer")];
        let dll = image(text, &ImageKind::Dll { name: "a.dll", exports: &exports }).expect("image");
        let optional = 0x40 + 24;
        assert_eq!(word(&dll, 0x40 + 22) & FILE_IS_DLL as u32, FILE_IS_DLL as u32);
        assert!(word(&dll, optional + 112) > 0 && word(&dll, optional + 116) > 40);
        let missing = [String::from("nowhere")];
        assert!(image(text, &ImageKind::Dll { name: "a.dll", exports: &missing }).unwrap_err().contains("nowhere"));
    }

    #[test]
    fn an_unknown_symbol_is_an_error() {
        let text = ".globl _start\n.text\n_start:\n    call nowhere\n";
        assert!(image(text, &CONSOLE).unwrap_err().contains("nowhere"));
    }
}
