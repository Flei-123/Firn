// SPDX-License-Identifier: MPL-2.0
//! Moves `.Lstk_table`/`.Lstk_ctx` (`../panic_stack`) out of the program: the
//! assembled octets are appended to the debug file, the program reserves the
//! same room in `.bss` and `loader_x86.s` fills it when a panic walks the
//! stack. The unwinder itself is unchanged.
//!
//! Trailer of the debug file: `table, contexts, build id (16), length (u64),
//! magic`. ELF readers ignore octets behind the last section.

use std::io::Write as _;
use std::path::Path;

const LOADER: &str = include_str!("loader_x86.s");
const MAGIC: &[u8; 8] = b"FIRNSTK1";
/// octets behind the table: build id, length, magic
const TRAILER: usize = 32;
/// The loader prints these in front of the path of the debug file.
const MISSING: &str = "note: no call stack, the debug file is not there: ";
const FOREIGN: &str = "note: no call stack, the debug file belongs to another build: ";

const TABLE: &str = "\n.Lstk_table:\n";
const CONTEXTS: &str = "\n.Lstk_ctx:\n";
const WALK: &str = "\n.Lstk_walk:\n";
const END: &str = ".text\n";
const SYM_TABLE: &str = "firn_stk_table";
const SYM_CONTEXTS: &str = "firn_stk_ctx";
const SYM_END: &str = "firn_stk_end";

pub(super) struct Table {
    /// octets of `.Lstk_table`, followed by those of `.Lstk_ctx`
    blob: Vec<u8>,
    table_len: usize,
}

pub(super) fn supported() -> bool {
    crate::target::active() == crate::target::Target::X86_64 && !crate::target::windows() && !crate::target::macos()
}

pub(super) fn present(asm: &str) -> bool {
    asm.contains(TABLE) && asm.contains(WALK)
}

/// The text with the table split in three: (before, table and contexts, after).
fn cut(asm: &str) -> (&str, &str, &str) {
    let from = asm.find(TABLE).map_or(asm.len(), |i| i + 1);
    let len = asm[from..].find(END).unwrap_or(asm.len() - from);
    (&asm[..from], &asm[from..from + len], &asm[from + len..])
}

fn label(symbol: &str) -> String {
    format!(".globl {symbol}\n{symbol}:\n")
}

/// The same program with linker symbols around the two parts of the table.
pub(super) fn mark(asm: &str) -> String {
    let (before, table, after) = cut(asm);
    let table = table.replacen(CONTEXTS, &format!("\n{}.Lstk_ctx:\n", label(SYM_CONTEXTS)), 1);
    [before, &label(SYM_TABLE), &table, &label(SYM_END), after].concat()
}

pub(super) fn extract(program: &[u8]) -> Result<Table, String> {
    let missing = || "the linked program has no stack table symbols".to_string();
    let blob = super::image::between(program, SYM_TABLE, SYM_END).ok_or_else(missing)?.to_vec();
    let table_len = super::image::between(program, SYM_TABLE, SYM_CONTEXTS).ok_or_else(missing)?.len();
    Ok(Table { blob, table_len })
}

fn id_octets(id: &str) -> Vec<u8> {
    (0..id.len() / 2).filter_map(|i| u8::from_str_radix(&id[2 * i..2 * i + 2], 16).ok()).collect()
}

pub(super) fn append(debug: &Path, table: &Table, id: &str) -> Result<(), String> {
    let mut tail = table.blob.clone();
    tail.extend(id_octets(id));
    tail.extend((table.blob.len() as u64).to_le_bytes());
    tail.extend(MAGIC);
    std::fs::OpenOptions::new()
        .append(true)
        .open(debug)
        .and_then(|mut file| file.write_all(&tail))
        .map_err(|e| format!("cannot write '{}': {e}", debug.display()))
}

/// The program without the table: room in `.bss`, the expected build ID and
/// the loader in front of the walker.
pub(super) fn externalize(asm: &str, table: &Table, id: &str) -> String {
    let (before, _, after) = cut(asm);
    let id: Vec<String> = id_octets(id).iter().map(u8::to_string).collect();
    let room = format!(
        ".section .bss,\"aw\",@nobits\n.Lstk_table:\n    .zero {}\n.Lstk_ctx:\n    .zero {}\n",
        table.table_len,
        table.blob.len() - table.table_len
    );
    let loader = loader(table.blob.len());
    let expected = format!("{}\n.Lstk_id:\n    .byte {}\n", crate::target::rodata(), id.join(", "));
    let program = [before, &room, &expected, END, &loader, after].concat();
    // Every caller of the walker goes through the loader first.
    program.replacen(WALK, "\n.Lstk_walk_loaded:\n", 1)
}

fn loader(length: usize) -> String {
    let values = [
        ("@LENGTH@", length.to_string()),
        ("@FROM_END@", (length + TRAILER).to_string()),
        ("@MISSING@", MISSING.to_string()),
        ("@MISSING_LEN@", MISSING.len().to_string()),
        ("@FOREIGN@", FOREIGN.to_string()),
        ("@FOREIGN_LEN@", FOREIGN.len().to_string()),
    ];
    values.iter().fold(LOADER.to_string(), |text, (name, value)| text.replace(name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASM: &str = "x:\n.Lstk_walk:\n    ret\n.section .rodata\n.Lstk_table:\n    .byte 0\n.Lstk_ctx:\n.text\ny:\n";

    #[test]
    fn the_table_is_marked_and_moved_out() {
        let marked = mark(ASM);
        assert!(marked.contains("firn_stk_table:\n.Lstk_table:"));
        assert!(marked.contains("firn_stk_ctx:\n.Lstk_ctx:"));
        let table = Table { blob: vec![0; 5], table_len: 3 };
        let moved = externalize(ASM, &table, "00ff");
        assert!(moved.contains(".Lstk_table:\n    .zero 3\n.Lstk_ctx:\n    .zero 2\n"));
        assert!(moved.contains(".Lstk_walk_loaded:\n    ret") && moved.contains("call .Lstk_load"));
        assert!(!moved.contains(".byte 0\n.Lstk_ctx"));
    }
}
