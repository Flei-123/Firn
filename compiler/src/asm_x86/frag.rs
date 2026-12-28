// SPDX-License-Identifier: MPL-2.0
//! One function's assembled form as a function cache entry.
//!
//! Some labels are numbered across the whole program, so one more panic in one
//! function renames them in all later ones. A fragment is parsed and stored
//! with these numbers counted per function, and gets the real ones back on use.

use super::fold::{self, Exit, Loc, Run};
use super::{Asm, BrKind, PendReloc, Piece, Target, N_SEC, SEC_TEXT};
use crate::fncache::asm_memo::Memo;
use crate::fncache::wire::{wire_enum, wire_struct, Reader, Wire};

/// Label families with program wide numbers (see `parcodegen.rs` and
/// `panic_stack/`).
const NUMBERED: [&str; 8] = [
    ".Lpanicmsg",
    ".Lfconst",
    ".Lstk",
    ".Lmcpy_small",
    ".Lmcpy_big",
    ".Lmcpy_done",
    ".Lcpuid_done_",
    ".Lcpuid_no7_",
];
pub(super) const PLACEHOLDER: &str = "__n";

/// The text with local numbers, and the real label of each.
fn normalize(text: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut real: Vec<String> = Vec::new();
    let mut seen: crate::fx::HashMap<&str, usize> = crate::fx::HashMap::default();
    let (mut done, mut from) = (0, 0);
    while let Some(p) = text[from..].find(".L") {
        let at = from + p;
        from = at + 2;
        let rest = &text[at..];
        let Some(prefix) = NUMBERED.iter().find(|p| rest.starts_with(**p)) else { continue };
        let len = prefix.len();
        let digits = rest[len..].bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let k = *seen.entry(&rest[..len + digits]).or_insert_with(|| {
            real.push(rest[..len + digits].to_string());
            real.len() - 1
        });
        out.push_str(&text[done..at + len]);
        out.push_str(PLACEHOLDER);
        out.push_str(&k.to_string());
        done = at + len + digits;
        from = done;
    }
    out.push_str(&text[done..]);
    (out, real)
}

fn restore(name: &mut String, real: &[String]) {
    if !name.starts_with(".L") {
        return;
    }
    let Some(at) = name.rfind(PLACEHOLDER) else { return };
    let Ok(k) = name[at + PLACEHOLDER.len()..].parse::<usize>() else { return };
    let Some(label) = real.get(k) else { return };
    if label.trim_end_matches(|c: char| c.is_ascii_digit()) == &name[..at] {
        name.clone_from(label);
    }
}

fn restore_all(a: &mut Asm, real: &[String]) {
    if real.is_empty() {
        return;
    }
    for piece in a.pieces.iter_mut().flatten() {
        match piece {
            Piece::Label { name } => restore(name, real),
            Piece::Branch { target, .. } => restore(&mut target.name, real),
            Piece::Fixed { relocs, .. } => relocs.iter_mut().for_each(|r| restore(&mut r.name, real)),
            Piece::Run(run) => {
                run.labels.iter_mut().for_each(|l| restore(&mut l.0, real));
                run.relocs.iter_mut().for_each(|r| restore(&mut r.name, real));
                run.exits.iter_mut().for_each(|e| restore(&mut e.target.name, real));
            }
            _ => {}
        }
    }
}

/// Parses one piece of the text. `scope` keeps numeric labels of different
/// pieces apart; `None` if the piece is not self contained or does not parse.
pub(super) fn parse(text: &str, scope: u64, section: usize, last: bool) -> Option<Asm> {
    let mut a = Asm::new();
    a.scope = scope;
    a.cur = section;
    a.feed(text).ok()?;
    let closed = a.numeric_open.is_empty() && !a.numeric_missing;
    // `.loc 1 0 0` marks runtime code without a source line and leaves no
    // entry, so losing it at a cut changes nothing.
    let waiting = a.pending_loc.is_some_and(|(_, line, _)| line != 0);
    (closed && (last || !waiting)).then_some(a)
}

/// `parse` and fold one function, through the cache when there is one.
pub(super) fn function(text: &str, memo: Option<&Memo>) -> Option<Asm> {
    // A table of label distances, not a function: on Windows the runtime's
    // `.globl` thunks follow the stack table, so it lands between two of them.
    // Its expressions keep the real label numbers.
    if text.contains(".uleb128") {
        return parse(text, Memo::key(text) as u64, SEC_TEXT, false);
    }
    let (local, real) = normalize(text);
    let key = Memo::key(&local);
    let scope = key as u64;
    let compute = || {
        let mut a = parse(&local, scope, SEC_TEXT, false)?;
        fold::fold(&mut a).ok()?;
        Some(a)
    };
    let mut a = match memo {
        Some(m) => m.through(key, compute)?,
        None => compute()?,
    };
    restore_all(&mut a, &real);
    Some(a)
}

wire_struct!(Target { name });
wire_struct!(PendReloc { at, name, kind, addend });
wire_struct!(Run { bytes, relocs, exits, labels, locs });
wire_struct!(Exit { at, kind, target });
wire_struct!(Loc { at, file, line, col });
wire_enum!(BrKind { 0 => Jmp, 1 => Jcc(cc), 2 => Call });
/// Written by hand: `Uleb` has no stored form (`storable`).
impl Wire for Piece {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Piece::Fixed { bytes, relocs } => {
                out.push(0);
                bytes.put(out);
                relocs.put(out);
            }
            Piece::Branch { kind, target } => {
                out.push(1);
                kind.put(out);
                target.put(out);
            }
            Piece::Align { n } => {
                out.push(2);
                n.put(out);
            }
            Piece::Label { name } => {
                out.push(3);
                name.put(out);
            }
            Piece::Loc { file, line, col } => {
                out.push(4);
                file.put(out);
                line.put(out);
                col.put(out);
            }
            Piece::Run(run) => {
                out.push(5);
                run.put(out);
            }
            Piece::Uleb { .. } => unreachable!("`storable` keeps these out of the cache"),
        }
    }

    fn get(r: &mut Reader) -> Option<Piece> {
        Some(match r.byte()? {
            0 => Piece::Fixed { bytes: Wire::get(r)?, relocs: Wire::get(r)? },
            1 => Piece::Branch { kind: Wire::get(r)?, target: Wire::get(r)? },
            2 => Piece::Align { n: Wire::get(r)? },
            3 => Piece::Label { name: Wire::get(r)? },
            4 => Piece::Loc { file: Wire::get(r)?, line: Wire::get(r)?, col: Wire::get(r)? },
            5 => Piece::Run(Wire::get(r)?),
            _ => return None,
        })
    }
}

/// Fragments with `.file` or `.uleb128` lines are not stored: neither occurs
/// inside a function.
impl Wire for Asm {
    fn put(&self, out: &mut Vec<u8>) {
        for pieces in &self.pieces {
            pieces.put(out);
        }
        self.aligns.iter().for_each(|a| a.put(out));
        self.globals.put(out);
        self.cur.put(out);
    }

    fn get(r: &mut Reader) -> Option<Asm> {
        let mut a = Asm::new();
        for i in 0..N_SEC {
            a.pieces[i] = Vec::get(r)?;
        }
        for i in 0..N_SEC {
            a.aligns[i] = u64::get(r)?;
        }
        a.globals = Vec::get(r)?;
        a.cur = usize::get(r)?;
        Some(a)
    }
}

/// Only what `get` brings back may be stored.
pub(crate) fn storable(a: &Asm) -> bool {
    a.files.is_empty() && !a.pieces.iter().flatten().any(|p| matches!(p, Piece::Uleb { .. }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_between_two_functions_keeps_its_labels() {
        let text = ".globl f\nf:\n.Lstk7:\n    ret\n.Lstk8:\n.section .rodata\n    .uleb128 .Lstk8 - .Lstk7\n";
        let done = function(text, None).expect("parses").finish().expect("finds both labels");
        assert_eq!(done.sections[crate::asm_x86::SEC_RODATA].bytes, [1]);
    }

    #[test]
    fn numbered_labels_are_counted_per_function_and_restored() {
        let (a, real_a) = normalize("lea rax, [rip+.Lpanicmsg7]\n.Lstk40:\n.Lstk_anchor:\n.Lcpuid_no7_3:");
        let (b, real_b) = normalize("lea rax, [rip+.Lpanicmsg9]\n.Lstk52:\n.Lstk_anchor:\n.Lcpuid_no7_8:");
        assert_eq!(a, b);
        assert_eq!(real_a, [".Lpanicmsg7", ".Lstk40", ".Lcpuid_no7_3"]);
        let mut name = ".Lstk__n1".to_string();
        restore(&mut name, &real_b);
        assert_eq!(name, ".Lstk52");
    }
}
