// SPDX-License-Identifier: MPL-2.0
//! Cuts the token stream of one file into its declarations, without parsing it.
//!
//! The boundaries equal those of `parser::program` and `impls::hook_item`; the
//! test at the end compares them over every file of the library. A file this
//! cannot cut (a missing brace, an unknown start) yields `None`.

use crate::lexer::{TokKind, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Import,
    Export,
    Profile,
    Comptime,
    /// `fn` in all its forms outside of an `impl` block
    Function,
    /// `struct`, `enum`, `interface`, `gc class`, `error`
    Type,
    /// `const`, `static`
    Value,
    /// `type X = T`
    Alias,
    /// Head and closing brace of an `impl` block; its methods follow as items of their own
    Impl,
    /// a method of the closest `Impl` before it
    Method,
}

/// One declaration as half open token ranges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub kind: Kind,
    /// What it declares; empty for `import`, `export`, `profile`, `comptime`. The type for `Impl`.
    pub name: String,
    pub start: u32,
    pub end: u32,
    /// The braces of a function body, `start..end`.
    pub body: Option<(u32, u32)>,
    /// `impl I for T`: `I`.
    pub interface: Option<String>,
}

struct Cutter<'a> {
    toks: &'a [Token],
    pos: usize,
    out: Vec<Item>,
}

/// The declarations of a file in source order; the `Eof` token belongs to none.
pub(crate) fn split(toks: &[Token]) -> Option<Vec<Item>> {
    let mut c = Cutter { toks, pos: 0, out: Vec::new() };
    loop {
        c.skip_semicolons();
        if c.at(&TokKind::Eof) {
            return Some(c.out);
        }
        c.item()?;
    }
}

impl Cutter<'_> {
    fn kind(&self, ahead: usize) -> &TokKind {
        self.toks.get(self.pos + ahead).map_or(&TokKind::Eof, |t| &t.kind)
    }

    fn at(&self, k: &TokKind) -> bool {
        self.kind(0) == k
    }

    fn word(&self, ahead: usize) -> Option<&str> {
        match self.kind(ahead) {
            TokKind::Ident(w) => Some(w),
            _ => None,
        }
    }

    fn name(&self, ahead: usize) -> Option<String> {
        self.word(ahead).map(str::to_string)
    }

    fn skip_semicolons(&mut self) {
        while self.at(&TokKind::Semi) {
            self.pos += 1;
        }
    }

    /// Position behind the bracket that closes the one at `from`.
    fn behind_bracket(&self, from: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (i, t) in self.toks.iter().enumerate().skip(from) {
            match t.kind {
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                TokKind::Eof => return None,
                _ => {}
            }
        }
        None
    }

    /// First token from `from` on, outside of any bracket, that `wanted` accepts.
    fn find_outside(&self, from: usize, wanted: impl Fn(&Self, usize) -> bool) -> Option<usize> {
        let mut i = from;
        loop {
            if wanted(self, i) {
                return Some(i);
            }
            i = match self.toks.get(i)?.kind {
                TokKind::Eof => return None,
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => self.behind_bracket(i)?,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => return None,
                _ => i + 1,
            };
        }
    }

    fn is(&self, at: usize, k: &TokKind) -> bool {
        self.toks.get(at).is_some_and(|t| t.kind == *k)
    }

    fn push(&mut self, kind: Kind, name: String, start: usize, end: usize) {
        self.out.push(Item { kind, name, start: start as u32, end: end as u32, body: None, interface: None });
        self.pos = end;
    }

    fn attributes(&mut self) -> Option<()> {
        while self.at(&TokKind::Hash) {
            self.pos = self.behind_bracket(self.pos + 1)?;
            self.skip_semicolons();
        }
        Some(())
    }

    fn item(&mut self) -> Option<()> {
        let start = self.pos;
        self.attributes()?;
        match self.kind(0) {
            TokKind::KwImport => self.import(start),
            TokKind::KwExport => {
                let end = self.behind_bracket(self.pos + 1)?;
                self.push(Kind::Export, String::new(), start, end)
            }
            TokKind::KwProfile => self.push(Kind::Profile, String::new(), start, self.pos + 2),
            TokKind::KwComptime => {
                let end = self.behind_bracket(self.pos + 1)?;
                self.push(Kind::Comptime, String::new(), start, end)
            }
            TokKind::KwStruct | TokKind::KwEnum | TokKind::KwError => self.braced(Kind::Type, 1, start)?,
            TokKind::KwConst | TokKind::KwStatic if !matches!(self.kind(1), TokKind::KwFn) => self.value(start)?,
            _ => self.worded_item(start)?,
        }
        Some(())
    }

    /// Items that start with a word that is no keyword everywhere, and functions.
    fn worded_item(&mut self, start: usize) -> Option<()> {
        match (self.word(0), self.kind(1)) {
            (Some("impl"), TokKind::Ident(_)) => self.impl_block(start),
            (Some("interface"), TokKind::Ident(_)) => self.braced(Kind::Type, 1, start),
            (Some("gc"), TokKind::Ident(w)) if w == "class" => self.braced(Kind::Type, 2, start),
            (Some("type"), TokKind::Ident(_)) => {
                let name = self.name(1)?;
                let end = self.end_of_value(self.pos + 2);
                self.push(Kind::Alias, name, start, end);
                Some(())
            }
            _ => self.function(Kind::Function, start),
        }
    }

    fn import(&mut self, start: usize) {
        let mut at = self.pos + 2;
        while self.is(at, &TokKind::Dot) {
            at += 2;
        }
        if self.is(at, &TokKind::KwAs) {
            at += 2;
        }
        self.push(Kind::Import, String::new(), start, at);
    }

    /// `<words> Name … { … }`.
    fn braced(&mut self, kind: Kind, name_at: usize, start: usize) -> Option<()> {
        let name = self.name(name_at)?;
        let open = self.find_outside(self.pos + name_at + 1, |c, i| c.is(i, &TokKind::LBrace))?;
        let end = self.behind_bracket(open)?;
        self.push(kind, name, start, end);
        Some(())
    }

    fn value(&mut self, start: usize) -> Option<()> {
        let name_at = 1 + usize::from(matches!(self.kind(1), TokKind::KwMut));
        let name = self.name(name_at)?;
        let end = self.end_of_value(self.pos + name_at + 1);
        self.push(Kind::Value, name, start, end);
        Some(())
    }

    /// A `const`, `static` or `type` has no closing token: it ends where the next item starts.
    fn end_of_value(&self, from: usize) -> usize {
        self.find_outside(from, |c, i| c.starts_item(i)).unwrap_or(self.toks.len())
    }

    fn starts_item(&self, at: usize) -> bool {
        let next = self.toks.get(at + 1).map(|t| &t.kind);
        match &self.toks[at.min(self.toks.len() - 1)].kind {
            TokKind::Eof | TokKind::Semi | TokKind::Hash => true,
            TokKind::KwImport | TokKind::KwExport | TokKind::KwProfile | TokKind::KwComptime => true,
            TokKind::KwStruct | TokKind::KwEnum | TokKind::KwConst | TokKind::KwStatic | TokKind::KwExtern => true,
            TokKind::KwFn | TokKind::KwError => matches!(next, Some(TokKind::Ident(_))),
            TokKind::Ident(w) => match w.as_str() {
                "impl" | "interface" | "gc" | "type" => matches!(next, Some(TokKind::Ident(_))),
                "async" | "unsafe" => matches!(next, Some(TokKind::KwFn)),
                _ => false,
            },
            _ => false,
        }
    }

    fn function(&mut self, kind: Kind, start: usize) -> Option<()> {
        // `const`, `extern`, `async`, `unsafe`, `priv` in front of `fn`
        let word = (0..4).find(|&i| matches!(self.kind(i), TokKind::KwFn))?;
        let name = self.name(word + 1)?;
        let is_extern = matches!(self.kind(0), TokKind::KwExtern);
        let head = self.pos + word + 2;
        let stop = if is_extern { TokKind::Semi } else { TokKind::LBrace };
        let at = self.find_outside(head, |c, i| c.is(i, &stop))?;
        let end = if is_extern { at + 1 } else { self.behind_bracket(at)? };
        self.push(kind, name, start, end);
        if !is_extern {
            self.out.last_mut()?.body = Some((at as u32, end as u32));
        }
        Some(())
    }

    fn impl_block(&mut self, start: usize) -> Option<()> {
        let open = self.find_outside(self.pos + 1, |c, i| c.is(i, &TokKind::LBrace))?;
        let end = self.behind_bracket(open)?;
        let for_at = (self.pos..open).find(|&i| self.is(i, &TokKind::KwFor));
        let interface = for_at.and_then(|_| self.name(1));
        let name = self.name(for_at.map_or(1, |at| at + 1 - self.pos))?;
        let head = self.out.len();
        self.push(Kind::Impl, name, start, end);
        self.out[head].interface = interface;
        self.pos = open + 1;
        loop {
            self.skip_semicolons();
            if self.at(&TokKind::RBrace) {
                break;
            }
            let start = self.pos;
            self.attributes()?;
            if self.word(0) == Some("type") {
                self.pos = self.end_of_value(self.pos + 2).min(end - 1);
                continue;
            }
            self.function(Kind::Method, start)?;
        }
        self.pos = end;
        Some(())
    }
}
