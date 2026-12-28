// SPDX-License-Identifier: MPL-2.0
//! The pass over the whole text: symbol table and the octets of every section,
//! once `relax.rs` has settled the lengths.

use super::relax::{relax, Labels, Layout};
use super::{
    push_nops, Asm, Assembled, BrKind, Piece, Reloc, Section, Sym, N_SEC, R_X86_64_PLT32, SEC_DEBUG_ABBREV, SEC_TEXT,
};
use crate::asm_dwarf::LineEntry;
use crate::fx::{HashMap, HashSet};
use crate::x86enc::{self as E, Buf, Inst, Opnd};

impl Asm {
    /// Computes lengths and offsets and builds the finished sections.
    pub fn finish(mut self) -> Result<Assembled, String> {
        let is_global: HashSet<&str> = self.globals.iter().map(String::as_str).collect();
        let Layout { labels, sizes } = relax(&self.pieces, &is_global)?;

        // --- symbol table --------------------------------------------
        // `as` writes the section symbols first, then the local ones, then
        // the global ones. We need the section symbols anyway: relocations
        // against local labels go through them.
        let secnames: [&'static str; N_SEC] =
            [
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
        let mut symbols: Vec<Sym> = Vec::new();
        let mut symidx: HashMap<String, usize> = HashMap::default();
        let mut sec_syms = [0usize; N_SEC];
        for (i, n) in secnames.iter().enumerate() {
            if i >= SEC_DEBUG_ABBREV && self.pieces[i].is_empty() {
                continue;
            }
            sec_syms[i] = symbols.len();
            symbols.push(Sym {
                name: (*n).to_string(),
                section: Some(i),
                value: 0,
                global: false,
                is_section: true,
            });
        }
        for g in &self.globals {
            if symidx.contains_key(g.as_str()) {
                continue;
            }
            let (sec, val) = labels.get(g).map_or((None, 0), |(s, v)| (Some(s), v));
            symidx.insert(g.clone(), symbols.len());
            symbols.push(Sym {
                name: g.clone(),
                section: sec,
                value: val,
                global: true,
                is_section: false,
            });
        }

        // --- write the octets ----------------------------------------
        let mut sections: Vec<Section> = (0..N_SEC)
            .map(|i| Section {
                name: secnames[i],
                bytes: Vec::new(),
                relocs: Vec::new(),
                align: self.aligns[i],
            })
            .collect();

        let mut lines: Vec<LineEntry> = Vec::new();
        for sec in 0..N_SEC {
            for (p, size) in self.pieces[sec].iter().zip(&sizes[sec]) {
                let base = sections[sec].bytes.len() as u64;
                match p {
                    Piece::Label { .. } => {}
                    Piece::Uleb { value } => {
                        let v = value.value(|name| labels.get(name))?;
                        crate::asm_uleb::encode(v, *size as u8, &mut sections[sec].bytes);
                    }
                    &Piece::Loc { file, line, col } => {
                        if sec != SEC_TEXT || line == 0 {
                            continue;
                        }
                        lines.push(LineEntry { addr: base, file, line, col });
                    }
                    &Piece::Align { n } => {
                        let r = base % n;
                        if r != 0 {
                            let pad = (n - r) as usize;
                            if sec == SEC_TEXT {
                                push_nops(&mut sections[sec].bytes, pad);
                            } else {
                                sections[sec].bytes.extend(std::iter::repeat(0u8).take(pad));
                            }
                        }
                    }
                    Piece::Fixed { .. } | Piece::Run(_) => {
                        let (bytes, relocs) = match p {
                            Piece::Fixed { bytes, relocs } => (bytes, relocs),
                            Piece::Run(run) => {
                                if sec == SEC_TEXT {
                                    lines.extend(run.locs.iter().filter(|l| l.line != 0).map(|l| {
                                        LineEntry { addr: base + l.at as u64, file: l.file, line: l.line, col: l.col }
                                    }));
                                }
                                (&run.bytes, &run.relocs)
                            }
                            _ => unreachable!(),
                        };
                        sections[sec].bytes.extend_from_slice(&bytes);
                        for r in relocs {
                            let (si, extra) = sym_for(
                                &r.name,
                                &labels,
                                &is_global,
                                &sec_syms,
                                &mut symbols,
                                &mut symidx,
                            );
                            sections[sec].relocs.push(Reloc {
                                offset: base + r.at as u64,
                                sym: si,
                                kind: r.kind,
                                addend: r.addend + extra,
                            });
                        }
                    }
                    Piece::Branch { kind, target, .. } => {
                        let kind = *kind;
                        let near = labels.get(&target.name).filter(|(tsec, _)| {
                            *tsec == sec && (kind != BrKind::Call || !is_global.contains(target.name.as_str()))
                        });
                        if let Some((_, to)) = near {
                            let long = *size == br_len(kind, true) as u64;
                            encode_rel(kind, long, to as i64 - (base + size) as i64, &mut sections[sec].bytes)?;
                        } else {
                            let mut buf = Buf::new();
                            let o = Opnd::Rel { disp: 0, fix: Some(0), short: false };
                            let inst = match kind {
                                BrKind::Jmp => Inst::Jmp(o),
                                BrKind::Call => Inst::Call(o),
                                BrKind::Jcc(cc) => Inst::Jcc { cc, target: o },
                            };
                            E::encode(&mut buf, &inst)?;
                            let f = buf.fixups[0];
                            sections[sec].bytes.extend_from_slice(&buf.code);
                            let (si, extra) = sym_for(
                                &target.name,
                                &labels,
                                &is_global,
                                &sec_syms,
                                &mut symbols,
                                &mut symidx,
                            );
                            // jump/call to a symbol: PLT32, addend -4.
                            sections[sec].relocs.push(Reloc {
                                offset: base + f.at as u64,
                                sym: si,
                                kind: R_X86_64_PLT32,
                                addend: extra - 4,
                            });
                        }
                    }
                }
            }
        }

        Ok(Assembled { sections, symbols, files: std::mem::take(&mut self.files), lines })
    }
}

/// Finds (or creates) the symbol a relocation runs against.
///
/// The rule `as` applies is in here: a **local** label gets no row of its own
/// in the symbol table; the relocation runs against the **section symbol**
/// and the label's offset moves into the addend. A **global** symbol stands
/// for itself.
fn sym_for(
    name: &str,
    labels: &Labels,
    is_global: &HashSet<&str>,
    sec_syms: &[usize; N_SEC],
    symbols: &mut Vec<Sym>,
    symidx: &mut HashMap<String, usize>,
) -> (usize, i64) {
    if is_global.contains(name) {
        if let Some(i) = symidx.get(name) {
            return (*i, 0);
        }
    }
    if let Some((sec, off)) = labels.get(name) {
        if !is_global.contains(name) {
            return (sec_syms[sec], off as i64);
        }
        return (symidx[name], 0);
    }
    // unknown → external symbol
    if let Some(i) = symidx.get(name) {
        return (*i, 0);
    }
    let i = symbols.len();
    symidx.insert(name.to_string(), i);
    symbols.push(Sym {
        name: name.to_string(),
        section: None,
        value: 0,
        global: true,
        is_section: false,
    });
    (i, 0)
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
