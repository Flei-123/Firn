// SPDX-License-Identifier: MPL-2.0
//! The stack table in `.rodata`. The format is shared with firnc1 and is read
//! by `lib/firnc1/panicstack_x86.s and unwind_a64.s`; `compiler/src/panic_stack/README.md` defines it.

use super::sites::Pos;
use crate::fir::InlinedAt;
use crate::fx::HashMap;
use std::fmt::Write as _;

const NEW_FUNCTION: u64 = 1;
const INLINED: u64 = 2;
const NEW_FILE: u64 = 4;

/// Strings of the table. They go into the pool of the panic messages, after
/// the fixed words, so `id` = `base` + position.
pub(super) struct Strings {
    pub(super) base: usize,
    pub(super) list: Vec<String>,
    ids: HashMap<String, usize>,
}

impl Strings {
    pub(super) fn new(base: usize) -> Strings {
        Strings { base, list: Vec::new(), ids: HashMap::default() }
    }

    fn id(&mut self, s: &str) -> u64 {
        let next = self.base + self.list.len();
        let id = *self.ids.entry(s.to_string()).or_insert(next);
        if id == next {
            self.list.push(s.to_string());
        }
        id as u64
    }
}

/// One inlined level: where the call stood and in which function.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Context {
    line: u32,
    name: u64,
    file: u64,
    parent: u64,
}

pub(super) struct Table<'a> {
    pub(super) strings: Strings,
    files: &'a [String],
    /// String id per entry of `files`, once a site named it.
    file_ids: Vec<Option<u64>>,
    records: String,
    contexts: Vec<Context>,
    context_ids: HashMap<Context, u64>,
    previous: String,
    line: u32,
    file: u64,
}

/// The function whose sites are being added.
pub(super) struct Owner<'a> {
    pub(super) name: &'a str,
    pub(super) frame: u32,
    pub(super) inlined: &'a [InlinedAt],
}

impl<'a> Table<'a> {
    pub(super) fn new(anchor: &str, files: &'a [String], word_count: usize) -> Table<'a> {
        Table {
            strings: Strings::new(word_count),
            files,
            file_ids: vec![None; files.len()],
            records: String::new(),
            contexts: Vec::new(),
            context_ids: HashMap::default(),
            previous: anchor.to_string(),
            line: 0,
            file: 0,
        }
    }

    /// Adds the site whose return address is `label`; sites come in text order.
    pub(super) fn add(&mut self, label: &str, pos: Pos, owner: &Owner, first_of_function: bool) {
        let file = self.file_id(pos.file);
        let context = self.context(owner, pos.inl);
        let mut tag = 0;
        if first_of_function {
            tag |= NEW_FUNCTION;
            self.line = 0;
        } else if file != self.file {
            tag |= NEW_FILE;
        }
        if context != 0 {
            tag |= INLINED;
        }
        let delta = i64::from(pos.line) - i64::from(self.line);
        tag |= (((delta << 1) ^ (delta >> 63)) as u64) << 3;
        let _ = writeln!(self.records, "    .uleb128 {} - {}\n    .uleb128 {}", label, self.previous, tag);
        if first_of_function {
            self.header(owner, file);
        } else if tag & NEW_FILE != 0 {
            self.uleb(file);
        }
        if context != 0 {
            self.uleb(context);
        }
        (self.line, self.file, self.previous) = (pos.line, file, label.to_string());
    }

    fn header(&mut self, owner: &Owner, file: u64) {
        self.uleb(u64::from(owner.frame));
        self.uleb(file);
        let name = display_name(owner.name);
        self.uleb(name.len() as u64);
        let _ = writeln!(self.records, "    .ascii \"{}\"", crate::fir::asm_escape(name));
    }

    fn uleb(&mut self, v: u64) {
        let _ = writeln!(self.records, "    .uleb128 {}", v);
    }

    fn file_id(&mut self, file: u32) -> u64 {
        let known = (file as usize).checked_sub(1).filter(|k| *k < self.files.len());
        let Some(k) = known else { return self.strings.id("?") };
        *self.file_ids[k].get_or_insert_with(|| self.strings.id(&self.files[k]))
    }

    /// The table index (1-based) of the chain `inl` of `owner`.
    fn context(&mut self, owner: &Owner, inl: u32) -> u64 {
        let Some(site) = (inl as usize).checked_sub(1).and_then(|k| owner.inlined.get(k)) else {
            return 0;
        };
        let parent = self.context(owner, site.call.inl);
        let call_file = if site.call.is_none() { 0 } else { site.call.file + 1 };
        let ctx = Context {
            line: site.call.line,
            name: self.strings.id(display_name(&site.func)),
            file: self.file_id(call_file),
            parent,
        };
        let next = self.contexts.len() as u64 + 1;
        let id = *self.context_ids.entry(ctx.clone()).or_insert(next);
        if id == next {
            self.contexts.push(ctx);
        }
        id
    }

    pub(super) fn asm(&self) -> String {
        let mut s = format!("{}\n.Lstk_table:\n{}    .byte 0\n.Lstk_ctx:\n", crate::target::rodata(), self.records);
        for c in &self.contexts {
            let _ = writeln!(s, "    .long {}, {}, {}, {}", c.line, c.name, c.file, c.parent);
        }
        s.push_str(".text\n");
        s
    }
}

/// A specialization (`apply#0#quotient`) is named like the function it copies.
fn display_name(name: &str) -> &str {
    match name.find('#') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::Loc;

    #[test]
    fn context_ids_past_16_bits_are_kept() {
        const COUNT: u32 = 65_537;
        let files = vec!["a.fi".to_string()];
        let at = |line, inl| Loc { file: 0, line, col: 1, inl };
        let mut inlined: Vec<InlinedAt> =
            (1..=COUNT).map(|line| InlinedAt { func: "g".to_string(), call: at(line, 0) }).collect();
        // one level deeper than the last of them: its parent id needs 17 bits, as in Certus
        inlined.push(InlinedAt { func: "h".to_string(), call: at(9, COUNT) });
        let owner = Owner { name: "f", frame: 0, inlined: &inlined };
        let mut t = Table::new(".La", &files, 8);
        for inl in 1..=COUNT + 1 {
            t.add(".L1", Pos { file: 1, line: 3, inl }, &owner, inl == 1);
        }
        let s = t.asm();
        assert!(s.contains(&format!(".long 9, 10, 8, {}\n", COUNT)), "{}", &s[s.len() - 200..]);
    }

    #[test]
    fn a_header_comes_once_and_chains_are_shared() {
        let files = vec!["a.fi".to_string()];
        let call = Loc { file: 0, line: 9, col: 1, inl: 0 };
        let inlined = vec![InlinedAt { func: "g".to_string(), call }];
        let owner = Owner { name: "f", frame: 0, inlined: &inlined };
        let mut t = Table::new(".La", &files, 8);
        t.add(".L1", Pos { file: 1, line: 3, inl: 1 }, &owner, true);
        t.add(".L2", Pos { file: 1, line: 2, inl: 1 }, &owner, false);
        let s = t.asm();
        assert_eq!(s.matches(".ascii \"f\"").count(), 1, "{}", s);
        assert_eq!(t.contexts.len(), 1);
        assert_eq!(t.strings.list, ["a.fi", "g"]);
        // line 2 after line 3: zigzag(-1) = 1, plus the INLINED bit
        assert!(s.contains(".uleb128 .L2 - .L1\n    .uleb128 10\n"), "{}", s);
    }
}
