// SPDX-License-Identifier: MPL-2.0
//! The top level declarations and imports of one file, read from its tokens.

use super::roles::ident_at;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};

/// Kinds the compiler keeps in program wide tables under the bare name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// enum, generic struct, `gc class`, interface, error set
    Type,
    GenericFn,
}

#[derive(Default)]
pub(super) struct FileDecls {
    pub(super) scoped: HashMap<String, Kind>,
    /// functions, structs, constants: the module renamer qualifies these
    pub(super) plain: HashSet<String>,
    pub(super) exports: HashSet<String>,
    /// (alias, dotted path)
    pub(super) imports: Vec<(String, String)>,
}

impl FileDecls {
    pub(super) fn exported(&self, name: &str) -> bool {
        self.exports.is_empty() || self.exports.contains(name)
    }
}

/// `toks` are those of file number `file`.
pub(super) fn read(file: u32, toks: &[Token]) -> FileDecls {
    let mut out = FileDecls { plain: crate::recheck::left_out(file), ..FileDecls::default() };
    let mut depth = 0i32;
    for i in 0..toks.len() {
        match &toks[i].kind {
            TokKind::LBrace => depth += 1,
            TokKind::RBrace => depth -= 1,
            TokKind::KwImport => read_import(toks, i, &mut out),
            TokKind::KwExport => read_export(toks, i, &mut out),
            _ if depth == 0 => read_declaration(toks, i, &mut out),
            _ => {}
        }
    }
    out
}

fn read_declaration(toks: &[Token], i: usize, out: &mut FileDecls) {
    let generic = matches!(toks.get(i + 2).map(|t| &t.kind), Some(TokKind::LBracket));
    let kind = match &toks[i].kind {
        TokKind::KwEnum | TokKind::KwError => Some(Kind::Type),
        TokKind::Ident(w) if w == "interface" => Some(Kind::Type),
        TokKind::Ident(w) if w == "class" && i >= 1 && ident_at(toks, i - 1) == Some("gc") => Some(Kind::Type),
        TokKind::KwStruct if generic => Some(Kind::Type),
        // a method with type parameters is no free generic function
        TokKind::KwFn if generic && !is_method(toks, i + 2) => Some(Kind::GenericFn),
        TokKind::KwFn | TokKind::KwStruct | TokKind::KwConst | TokKind::KwStatic => None,
        // An alias is this file's own name: without it a `gc class` elsewhere would capture the bare spelling.
        TokKind::Ident(w) if w == "type" => None,
        _ => return,
    };
    let is_mutable = matches!(toks.get(i + 1).map(|t| &t.kind), Some(TokKind::KwMut)); // `static mut X`
    let Some(name) = ident_at(toks, i + 1 + usize::from(is_mutable)) else { return };
    match kind {
        Some(k) => {
            out.scoped.insert(name.to_string(), k);
        }
        None => {
            out.plain.insert(name.to_string());
        }
    }
}

fn is_method(toks: &[Token], open: usize) -> bool {
    let mut depth = 0i32;
    for i in open..toks.len() {
        match toks[i].kind {
            TokKind::LBracket => depth += 1,
            TokKind::RBracket => {
                depth -= 1;
                if depth == 0 {
                    return crate::impls::receiver_at(toks, i + 2);
                }
            }
            _ => {}
        }
    }
    false
}

fn read_import(toks: &[Token], at: usize, out: &mut FileDecls) {
    let mut parts: Vec<&str> = Vec::new();
    let mut i = at + 1;
    while let Some(part) = ident_at(toks, i) {
        parts.push(part);
        i += 1;
        if toks.get(i).map(|t| &t.kind) != Some(&TokKind::Dot) {
            break;
        }
        i += 1;
    }
    let Some(last) = parts.last() else { return };
    let renamed = match toks.get(i).map(|t| &t.kind) {
        Some(TokKind::KwAs) => ident_at(toks, i + 1),
        _ => None,
    };
    out.imports.push((renamed.unwrap_or(last).to_string(), parts.join(".")));
}

fn read_export(toks: &[Token], at: usize, out: &mut FileDecls) {
    for t in toks.iter().skip(at + 1) {
        match &t.kind {
            TokKind::RBrace => break,
            TokKind::Ident(n) => {
                out.exports.insert(n.clone());
            }
            _ => {}
        }
    }
}
