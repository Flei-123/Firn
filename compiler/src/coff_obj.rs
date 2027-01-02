// SPDX-License-Identifier: MPL-2.0
//! PE/COFF object files (`firnc -c --target=x86_64-windows`) from the integrated assembler, so
//! that no `as` is needed. Executables and DLLs do not pass through here (`pe_image.rs`).
//! Debug sections are left out, as in the images.

use crate::asm_x86::{self, Assembled, R_RVA, R_X86_64_64, R_X86_64_PC32, R_X86_64_PLT32};

const MACHINE_AMD64: u16 = 0x8664;
const FILE_HEADER_SIZE: usize = 20;
const SECTION_HEADER_SIZE: usize = 40;
const RELOC_SIZE: usize = 10;

const CODE: u32 = 0x6000_0020;
const DATA: u32 = 0xC000_0040;
const READ_ONLY: u32 = 0x4000_0040;
const BSS: u32 = 0xC000_0080;
const MANY_RELOCS: u32 = 0x0100_0000;
const ALIGN_SHIFT: u32 = 20;
const MAX_ALIGN: u64 = 8192;

const REL_ADDR64: u16 = 1;
const REL_ADDR32NB: u16 = 3;
const REL_REL32: u16 = 4;

const CLASS_EXTERNAL: u8 = 2;
const CLASS_STATIC: u8 = 3;

struct ObjSection {
    name: &'static str,
    flags: u32,
    bytes: Vec<u8>,
    relocs: Vec<ObjReloc>,
}

struct ObjReloc {
    offset: u64,
    /// Number in `Assembled::symbols`, not yet in the COFF table.
    sym: usize,
    kind: u16,
}

struct SymbolTable {
    records: Vec<u8>,
    strings: Vec<u8>,
    /// COFF index of every symbol of the assembler that made it into the table.
    index: Vec<Option<u32>>,
}

/// The sections of the assembler that an object carries, with their COFF name and flags.
fn wanted() -> Vec<(usize, &'static str, u32)> {
    let mut all = vec![
        (asm_x86::SEC_TEXT, ".text", CODE),
        (asm_x86::SEC_DATA, ".data", DATA),
        (asm_x86::SEC_RODATA, ".rdata", READ_ONLY),
        (asm_x86::SEC_BSS, ".bss", BSS),
    ];
    // The linker sorts on the `$` suffix and so assembles one import table out of all objects.
    let idata = [".idata$2", ".idata$4", ".idata$5", ".idata$6", ".idata$7"];
    all.extend(asm_x86::SEC_IDATA.iter().zip(idata).map(|(&sec, name)| (sec, name, DATA)));
    all
}

pub fn write(a: &Assembled) -> Result<Vec<u8>, String> {
    // COFF section numbers count from 1; 0 means "not defined here".
    let mut number = vec![0u16; a.sections.len()];
    let mut sections = Vec::new();
    for (sec, name, flags) in wanted() {
        let used = !a.sections[sec].bytes.is_empty() || a.symbols.iter().any(|s| s.section == Some(sec));
        if used {
            sections.push(convert(a, sec, name, flags)?);
            number[sec] = sections.len() as u16;
        }
    }
    let table = symbol_table(a, &sections, &number)?;
    Ok(serialize(&sections, &table))
}

/// COFF has no addend field: it lives in the patched field itself, and REL32 counts from the
/// end of that field where ELF counts from its start (hence the `+ 4`).
fn convert(a: &Assembled, sec: usize, name: &'static str, flags: u32) -> Result<ObjSection, String> {
    let source = &a.sections[sec];
    let align = source.align.max(1).min(MAX_ALIGN).next_power_of_two();
    let mut bytes = source.bytes.clone();
    let mut relocs = Vec::new();
    for r in &source.relocs {
        let (kind, addend, width) = match r.kind {
            R_X86_64_PC32 | R_X86_64_PLT32 => (REL_REL32, r.addend + 4, 4),
            R_RVA => (REL_ADDR32NB, r.addend, 4),
            R_X86_64_64 => (REL_ADDR64, r.addend, 8),
            other => return Err(format!("relocation type {} does not fit a COFF object", other)),
        };
        let at = r.offset as usize;
        let field = bytes.get_mut(at..at + width).ok_or_else(|| format!("relocation outside {}", name))?;
        field.copy_from_slice(&addend.to_le_bytes()[..width]);
        relocs.push(ObjReloc { offset: r.offset, sym: r.sym, kind });
    }
    let flags = flags | (align.trailing_zeros() + 1) << ALIGN_SHIFT;
    Ok(ObjSection { name, flags, bytes, relocs })
}

/// Globals plus whatever a relocation names; other local labels are nobody's business.
fn symbol_table(a: &Assembled, sections: &[ObjSection], number: &[u16]) -> Result<SymbolTable, String> {
    let mut used: Vec<bool> = a.symbols.iter().map(|s| s.global && !s.name.is_empty()).collect();
    for r in sections.iter().flat_map(|s| &s.relocs) {
        used[r.sym] = true;
    }
    let mut table = SymbolTable { records: Vec::new(), strings: Vec::new(), index: vec![None; a.symbols.len()] };
    let mut count = 0;
    for (i, sym) in a.symbols.iter().enumerate().filter(|(i, _)| used[*i]) {
        let section = sym.section.map(|s| number[s]);
        if section == Some(0) {
            if sym.global {
                continue;
            }
            return Err(format!("symbol '{}' lies in a section an object does not carry", sym.name));
        }
        let name = match section {
            Some(n) if sym.is_section => sections[n as usize - 1].name,
            _ => sym.name.as_str(),
        };
        // An undefined symbol is always external, whatever the assembler calls it.
        let external = sym.global || section.is_none();
        push_name(&mut table, name);
        table.records.extend_from_slice(&(sym.value as u32).to_le_bytes());
        table.records.extend_from_slice(&section.unwrap_or(0).to_le_bytes());
        table.records.extend_from_slice(&[0, 0, if external { CLASS_EXTERNAL } else { CLASS_STATIC }, 0]);
        table.index[i] = Some(count);
        count += 1;
    }
    Ok(table)
}

/// Names up to eight octets stand in the record, longer ones in the string table.
fn push_name(table: &mut SymbolTable, name: &str) {
    let mut field = [0u8; 8];
    if name.len() <= field.len() {
        field[..name.len()].copy_from_slice(name.as_bytes());
    } else {
        // The offset counts the four size octets in front of the strings.
        field[4..].copy_from_slice(&(table.strings.len() as u32 + 4).to_le_bytes());
        table.strings.extend_from_slice(name.as_bytes());
        table.strings.push(0);
    }
    table.records.extend_from_slice(&field);
}

/// 16 bits hold the count; beyond that the first entry of the list carries the real one.
fn overflows(relocs: &[ObjReloc]) -> bool {
    relocs.len() >= u16::MAX as usize
}

fn reloc_octets(relocs: &[ObjReloc]) -> usize {
    (relocs.len() + overflows(relocs) as usize) * RELOC_SIZE
}

fn push_reloc(out: &mut Vec<u8>, offset: u32, sym: u32, kind: u16) {
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&sym.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
}

fn section_header(out: &mut Vec<u8>, s: &ObjSection, data_at: usize, relocs_at: usize) {
    let mut name = [0u8; 8];
    name[..s.name.len()].copy_from_slice(s.name.as_bytes());
    out.extend_from_slice(&name);
    let in_file = s.flags & 0x80 == 0 && !s.bytes.is_empty();
    let words = [
        0, // virtual size
        0, // virtual address
        s.bytes.len(),
        if in_file { data_at } else { 0 },
        if s.relocs.is_empty() { 0 } else { relocs_at },
        0, // line numbers
    ];
    for v in words {
        out.extend_from_slice(&(v as u32).to_le_bytes());
    }
    let count = s.relocs.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    let flags = if overflows(&s.relocs) { s.flags | MANY_RELOCS } else { s.flags };
    out.extend_from_slice(&flags.to_le_bytes());
}

/// Header, section headers, then data and relocations per section, symbols, strings.
fn serialize(sections: &[ObjSection], table: &SymbolTable) -> Vec<u8> {
    let in_file = |s: &ObjSection| if s.flags & 0x80 == 0 { s.bytes.len() } else { 0 };
    let mut at = FILE_HEADER_SIZE + sections.len() * SECTION_HEADER_SIZE;
    let mut headers = Vec::new();
    let mut body = Vec::new();
    for s in sections {
        let relocs_at = at + in_file(s);
        section_header(&mut headers, s, at, relocs_at);
        at = relocs_at + reloc_octets(&s.relocs);
        body.extend_from_slice(&s.bytes[..in_file(s)]);
        if overflows(&s.relocs) {
            push_reloc(&mut body, s.relocs.len() as u32 + 1, 0, 0);
        }
        for r in &s.relocs {
            // Every relocated symbol is in the table: `symbol_table` collected them.
            push_reloc(&mut body, r.offset as u32, table.index[r.sym].unwrap_or(0), r.kind);
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&MACHINE_AMD64.to_le_bytes());
    out.extend_from_slice(&(sections.len() as u16).to_le_bytes());
    out.extend_from_slice(&[0; 4]); // time stamp: none, the same source gives the same file
    out.extend_from_slice(&(at as u32).to_le_bytes());
    out.extend_from_slice(&(table.index.iter().flatten().count() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]); // no optional header, no characteristics
    out.extend(headers);
    out.extend(body);
    out.extend_from_slice(&table.records);
    out.extend_from_slice(&(table.strings.len() as u32 + 4).to_le_bytes());
    out.extend_from_slice(&table.strings);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(text: &str) -> Vec<u8> {
        write(&asm_x86::assemble(text).expect("assembles")).expect("object")
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_call_to_an_extern_becomes_rel32_without_addend() {
        let obj = object(".intel_syntax noprefix\n.text\n.globl entry\nentry:\n  call a_long_extern_name\n  ret\n");
        assert_eq!(&obj[..2], &MACHINE_AMD64.to_le_bytes());
        assert_eq!(&obj[FILE_HEADER_SIZE..FILE_HEADER_SIZE + 8], b".text\0\0\0");
        let data = u32_at(&obj, FILE_HEADER_SIZE + 20) as usize;
        let relocs = u32_at(&obj, FILE_HEADER_SIZE + 24) as usize;
        assert_eq!(u32_at(&obj, data + 1), 0, "the ELF addend -4 must not stay in the field");
        assert_eq!(u32_at(&obj, relocs), 1);
        assert_eq!(&obj[relocs + 8..relocs + 10], &REL_REL32.to_le_bytes());
        assert!(obj.windows(19).any(|w| w == b"a_long_extern_name\0"));
    }

    #[test]
    fn bss_has_a_size_but_no_octets() {
        let obj = object(".section .bss,\"aw\",@nobits\n    .p2align 3\nG_WORD:\n    .zero 4096\n.text\n");
        assert!(obj.len() < 4096);
    }
}
