// SPDX-License-Identifier: MPL-2.0
//! The pass over the whole text: symbol table and the octets of every section,
//! once `relax.rs` has settled the lengths.

use super::fold::{Exit, Run};
use super::relax::{relax, Labels, Layout};
use super::{
    push_nops, Asm, Assembled, BrKind, PendReloc, Piece, Reloc, Section, Sym, N_SEC, R_X86_64_PLT32, SEC_DEBUG_ABBREV,
    SEC_TEXT,
};
use crate::asm_dwarf::LineEntry;
use crate::fx::{HashMap, HashSet};
use crate::x86enc::{self as E, Buf, Inst, Opnd};

const SECTION_NAMES: [&str; N_SEC] = [
    ".text",
    ".data",
    ".rodata",
    ".note.GNU-stack",
    ".bss",
    ".debug_abbrev",
    ".debug_info",
    ".idata$2",
    ".idata$4",
    ".idata$5",
    ".idata$6",
    ".idata$7",
];

impl Asm {
    /// Computes lengths and offsets and builds the finished sections.
    pub fn finish(mut self) -> Result<Assembled, String> {
        let is_global: HashSet<&str> = self.globals.iter().map(String::as_str).collect();
        let Layout { labels, sizes } = relax(&self.pieces, &is_global)?;
        let has_section = std::array::from_fn(|i| i < SEC_DEBUG_ABBREV || !self.pieces[i].is_empty());
        let mut symbols = Symbols::new(&labels, &is_global, &self.globals, has_section);
        let known = symbols.list.len();
        let mut lines = Vec::new();
        let mut sections = Vec::with_capacity(N_SEC);
        for sec in 0..N_SEC {
            let mut out = Writer { sec, bytes: Vec::new(), relocs: Vec::new(), lines: &mut lines, symbols: &mut symbols };
            out.bytes.reserve_exact(sizes[sec].iter().sum::<u64>() as usize);
            for (p, size) in self.pieces[sec].iter().zip(&sizes[sec]) {
                out.piece(p, *size)?;
            }
            let Writer { bytes, relocs, .. } = out;
            sections.push(Section { name: SECTION_NAMES[sec], bytes, relocs, align: self.aligns[sec] });
        }
        let symbols = symbols.list;
        let folded = self.pieces[SEC_TEXT].iter().any(|p| matches!(p, Piece::Run(_)));
        if let Some(s) = symbols[known..].iter().find(|s| folded && s.name.starts_with(".L")) {
            return Err(format!("a folded function lost the label '{}'", s.name));
        }
        Ok(Assembled { sections, symbols, files: std::mem::take(&mut self.files), lines })
    }
}

/// The symbol table while it grows. `as` writes the section symbols first,
/// then the local ones, then the global ones; relocations against local labels
/// go through the section symbols.
struct Symbols<'a> {
    labels: &'a Labels<'a>,
    is_global: &'a HashSet<&'a str>,
    sections: [usize; N_SEC],
    list: Vec<Sym>,
    index: HashMap<String, usize>,
}

impl<'a> Symbols<'a> {
    fn new(
        labels: &'a Labels<'a>,
        is_global: &'a HashSet<&'a str>,
        globals: &[String],
        has_section: [bool; N_SEC],
    ) -> Symbols<'a> {
        let mut list = Vec::with_capacity(N_SEC + globals.len());
        let mut sections = [0usize; N_SEC];
        for (i, n) in SECTION_NAMES.iter().enumerate().filter(|(i, _)| has_section[*i]) {
            sections[i] = list.len();
            list.push(Sym { name: (*n).to_string(), section: Some(i), value: 0, global: false, is_section: true });
        }
        let mut index: HashMap<String, usize> = HashMap::default();
        for g in globals {
            if index.contains_key(g.as_str()) {
                continue;
            }
            let (section, value) = labels.get(g).map_or((None, 0), |(s, v)| (Some(s), v));
            index.insert(g.clone(), list.len());
            list.push(Sym { name: g.clone(), section, value, global: true, is_section: false });
        }
        Symbols { labels, is_global, sections, list, index }
    }

    /// Finds (or creates) the symbol a relocation runs against, and what goes
    /// into its addend.
    ///
    /// The rule `as` applies is in here: a **local** label gets no row of its
    /// own in the symbol table; the relocation runs against the **section
    /// symbol** and the label's offset moves into the addend. A **global**
    /// symbol stands for itself.
    fn resolve(&mut self, name: &str) -> (usize, i64) {
        if !self.is_global.contains(name) {
            if let Some((sec, off)) = self.labels.get(name) {
                return (self.sections[sec], off as i64);
            }
        }
        if let Some(i) = self.index.get(name) {
            return (*i, 0);
        }
        // unknown → external symbol
        let i = self.list.len();
        self.index.insert(name.to_string(), i);
        self.list.push(Sym { name: name.to_string(), section: None, value: 0, global: true, is_section: false });
        (i, 0)
    }

    /// Where a jump or call from section `sec` goes that needs no relocation.
    /// A call to a global symbol keeps one, as with `as`.
    fn place_of(&self, kind: BrKind, name: &str, sec: usize) -> Option<u64> {
        let (section, to) = self.labels.get(name)?;
        let settled = kind != BrKind::Call || !self.is_global.contains(name);
        (section == sec && settled).then_some(to)
    }
}

/// One section while it is written.
struct Writer<'w, 'a> {
    sec: usize,
    bytes: Vec<u8>,
    relocs: Vec<Reloc>,
    lines: &'w mut Vec<LineEntry>,
    symbols: &'w mut Symbols<'a>,
}

impl Writer<'_, '_> {
    fn piece(&mut self, p: &Piece, size: u64) -> Result<(), String> {
        let base = self.bytes.len() as u64;
        match p {
            Piece::Label { .. } => {}
            Piece::Uleb { value } => {
                let v = value.value(|name| self.symbols.labels.get(name))?;
                crate::asm_uleb::encode(v, size as u8, &mut self.bytes);
            }
            &Piece::Loc { file, line, col } => {
                if self.sec == SEC_TEXT && line != 0 {
                    self.lines.push(LineEntry { addr: base, file, line, col });
                }
            }
            &Piece::Align { n } => {
                let pad = (base.next_multiple_of(n) - base) as usize;
                if self.sec == SEC_TEXT {
                    push_nops(&mut self.bytes, pad);
                } else {
                    self.bytes.resize(self.bytes.len() + pad, 0);
                }
            }
            Piece::Fixed { bytes, relocs } => {
                self.bytes.extend_from_slice(bytes);
                relocs.iter().for_each(|r| self.reloc(base, r));
            }
            Piece::Run(run) => self.run(run, base)?,
            Piece::Branch { kind, target } => {
                let long = size == br_len(*kind, true) as u64;
                encode_rel(*kind, long, 0, &mut self.bytes)?;
                self.exit(base, *kind, &target.name, long)?;
            }
        }
        Ok(())
    }

    fn reloc(&mut self, base: u64, r: &PendReloc) {
        let (sym, extra) = self.symbols.resolve(&r.name);
        self.relocs.push(Reloc { offset: base + r.at as u64, sym, kind: r.kind, addend: r.addend + extra });
    }

    /// Relocations and exits go by address: that is their order in the file,
    /// and the order in which external symbols get their numbers.
    fn run(&mut self, run: &Run, base: u64) -> Result<(), String> {
        self.bytes.extend_from_slice(&run.bytes);
        if self.sec == SEC_TEXT {
            let known = run.locs.iter().filter(|l| l.line != 0);
            let entry = |l: &super::fold::Loc| LineEntry { addr: base + l.at as u64, file: l.file, line: l.line, col: l.col };
            self.lines.extend(known.map(entry));
        }
        let mut relocs = run.relocs.iter().peekable();
        for Exit { at, kind, target } in &run.exits {
            while let Some(r) = relocs.next_if(|r| r.at < *at) {
                self.reloc(base, r);
            }
            self.exit(base + *at as u64, *kind, &target.name, true)?;
        }
        relocs.for_each(|r| self.reloc(base, r));
        Ok(())
    }

    /// Fills in the distance of the jump or call at `at`, which the encoding
    /// ends with, or leaves it to the linker.
    fn exit(&mut self, at: u64, kind: BrKind, name: &str, long: bool) -> Result<(), String> {
        let end = at + br_len(kind, long) as u64;
        let Some(to) = self.symbols.place_of(kind, name, self.sec) else {
            let (sym, extra) = self.symbols.resolve(name);
            self.relocs.push(Reloc { offset: end - 4, sym, kind: R_X86_64_PLT32, addend: extra - 4 });
            return Ok(());
        };
        let distance = to as i64 - end as i64;
        let too_far = |_| format!("'{}' is too far away", name);
        let end = end as usize;
        if long {
            let distance = i32::try_from(distance).map_err(too_far)?;
            self.bytes[end - 4..end].copy_from_slice(&distance.to_le_bytes());
        } else {
            self.bytes[end - 1] = i8::try_from(distance).map_err(too_far)? as u8;
        }
        Ok(())
    }
}

/// A jump or call whose distance is known.
pub(super) fn encode_rel(kind: BrKind, long: bool, disp: i64, out: &mut Vec<u8>) -> Result<(), String> {
    let o = Opnd::Rel { disp, fix: None, short: !long };
    let inst = match kind {
        BrKind::Jmp => Inst::Jmp(o),
        BrKind::Call => Inst::Call(o),
        BrKind::Jcc(cc) => Inst::Jcc { cc, target: o },
    };
    let mut buf = Buf::new();
    E::encode(&mut buf, &inst)?;
    out.extend_from_slice(&buf.code);
    Ok(())
}

pub(super) fn br_len(kind: BrKind, long: bool) -> usize {
    match (kind, long) {
        (BrKind::Call, _) => 5,
        (BrKind::Jmp, false) => 2,
        (BrKind::Jmp, true) => 5,
        (BrKind::Jcc(_), false) => 2,
        (BrKind::Jcc(_), true) => 6,
    }
}
