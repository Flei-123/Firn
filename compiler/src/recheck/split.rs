// SPDX-License-Identifier: MPL-2.0
//! Cuts the token stream of one file into its declarations, without parsing it.
//!
//! The boundaries equal those of `parser::program` and `impls::hook_item`; the
//! test at the end compares them over every file of the library. A file this
//! cannot cut (a missing brace, an unknown start) yields `None`.

use super::carried;
use crate::lexer::{TokKind, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum Kind {
    Import,
    Export,
    Profile,
    Comptime,
    /// `fn` in all its forms outside of an `impl` block
    Function,
    /// `fn name[T](..)`
    GenericFunction,
    /// `struct`, `enum`, `interface`, `gc class`, `error`
    Type,
    Const,
    /// `body` is its initial value
    Static,
    /// `type X = T`
    Alias,
    /// What an `impl` block holds besides its methods: head, `type X = T`, closing brace
    ImplPart,
    Method,
}

impl Kind {
    /// Does only a line break or a `;` part it from the next declaration?
    pub(crate) fn ends_open(self) -> bool {
        matches!(self, Kind::Import | Kind::Export | Kind::Profile | Kind::Const | Kind::Static | Kind::Alias)
    }
}

/// One declaration. The items of a file, one after the other, are its tokens
/// without the semicolons between the declarations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub kind: Kind,
    /// What it declares; empty where nothing has a name.
    pub name: String,
    /// `T` or `I for T` for everything inside of an `impl` block.
    pub owner: String,
    pub start: usize,
    /// Where the part starts that nobody else needs: the `{` of a function, the initial value of
    /// a `static`. `end` if there is none.
    pub body: usize,
    pub end: usize,
    /// `const fn`: other declarations may be computed with its body.
    pub evaluated: bool,
    /// part of every partial program (`carried.rs`)
    pub pinned: bool,
}

struct Cutter<'a> {
    toks: &'a [Token],
    pos: usize,
    /// `Item::owner` of the `impl` block the cutter is in
    owner: String,
    out: Vec<Item>,
}

/// The declarations of a file in source order; the `Eof` token belongs to none.
pub(crate) fn split(toks: &[Token]) -> Option<Vec<Item>> {
    let mut c = Cutter { toks, pos: 0, owner: String::new(), out: Vec::new() };
    loop {
        c.skip_semicolons();
        if c.at(&TokKind::Eof) {
            carried::pin(&mut c.out, toks);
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
        self.push_with_body(kind, name, start, end, end);
    }

    fn push_with_body(&mut self, kind: Kind, name: String, start: usize, body: usize, end: usize) {
        self.out.push(Item { kind, name, owner: self.owner.clone(), start, body, end, evaluated: false, pinned: false });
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
        if matches!(self.kind(0), TokKind::KwConst) {
            self.push(Kind::Const, name, start, end);
        } else {
            let equals = self.find_outside(self.pos + name_at, |c, i| c.is(i, &TokKind::Assign))?;
            self.push_with_body(Kind::Static, name, start, equals + 1, end);
        }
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
        let generic = kind == Kind::Function && matches!(self.kind(word + 2), TokKind::LBracket);
        let kind = if generic { Kind::GenericFunction } else { kind };
        let is_extern = matches!(self.kind(0), TokKind::KwExtern);
        let stop = if is_extern { TokKind::Semi } else { TokKind::LBrace };
        let at = self.find_outside(self.pos + word + 2, |c, i| c.is(i, &stop))?;
        if is_extern {
            self.push(kind, name, start, at + 1);
        } else {
            let evaluated = (0..word).any(|i| matches!(self.kind(i), TokKind::KwConst));
            let end = self.behind_bracket(at)?;
            self.push_with_body(kind, name, start, at, end);
            self.out.last_mut()?.evaluated = evaluated;
        }
        Some(())
    }

    /// Methods become items of their own, everything between them an `ImplPart`.
    fn impl_block(&mut self, start: usize) -> Option<()> {
        let open = self.find_outside(self.pos + 1, |c, i| c.is(i, &TokKind::LBrace))?;
        let close = self.behind_bracket(open)? - 1;
        let for_at = (self.pos..open).find(|&i| self.is(i, &TokKind::KwFor));
        let first = self.name(1)?;
        self.owner = match for_at {
            Some(at) => format!("{} for {}", first, self.name(at + 1 - self.pos)?),
            None => first,
        };
        self.push(Kind::ImplPart, String::new(), start, open + 1);
        loop {
            self.skip_semicolons();
            let start = self.pos;
            if start >= close {
                break;
            }
            self.attributes()?;
            if self.word(0) == Some("type") {
                let end = self.end_of_value(self.pos + 2).min(close);
                self.push(Kind::ImplPart, String::new(), start, end);
            } else {
                self.function(Kind::Method, start)?;
            }
        }
        self.push(Kind::ImplPart, String::new(), close, close + 1);
        self.owner.clear();
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Diags;
    use std::path::Path;

    fn tokens(text: &str) -> Vec<Token> {
        crate::lexer::lex_file(text, 0, &mut Diags::new("test", text))
    }

    fn overview(text: &str) -> Vec<(Kind, String, String)> {
        split(&tokens(text)).unwrap().into_iter().map(|i| (i.kind, i.owner, i.name)).collect()
    }

    #[test]
    fn every_kind_of_declaration() {
        let text = "import std.io\nexport { a }\nconst N: usize = 3 + 1\nstatic mut S: u8 = 0;\n\
            type Idx = u32\nstruct P { x: i32 }\nerror E { Bad }\n#[inline]\nfn a(x: [u8; 2]) -> i32 { return 1 }\n\
            fn g[T](x: T) -> T { return x }\nextern fn puts(s: *u8) -> i32;\n\
            impl Show for P { type Out = u8\n fn show(self) { } unsafe fn raw(self) { { } } }";
        let of = |kind, owner: &str, name: &str| (kind, owner.to_string(), name.to_string());
        let expected = vec![
            of(Kind::Import, "", ""),
            of(Kind::Export, "", ""),
            of(Kind::Const, "", "N"),
            of(Kind::Static, "", "S"),
            of(Kind::Alias, "", "Idx"),
            of(Kind::Type, "", "P"),
            of(Kind::Type, "", "E"),
            of(Kind::Function, "", "a"),
            of(Kind::GenericFunction, "", "g"),
            of(Kind::Function, "", "puts"),
            of(Kind::ImplPart, "Show for P", ""),
            of(Kind::ImplPart, "Show for P", ""),
            of(Kind::Method, "Show for P", "show"),
            of(Kind::Method, "Show for P", "raw"),
            of(Kind::ImplPart, "Show for P", ""),
        ];
        assert_eq!(overview(text), expected);
    }

    #[test]
    fn an_open_brace_is_not_cut() {
        assert_eq!(split(&tokens("fn a() { if x { }")), None);
    }

    fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == crate::config::FILE_EXT) {
                out.push(path);
            }
        }
    }

    /// The items cover every token of every library file, and the parser finds the same functions.
    #[test]
    fn the_library_is_cut_like_the_parser_reads_it() {
        let mut files = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../lib"), &mut files);
        let mut compared = 0;
        for path in files {
            let toks = tokens(&std::fs::read_to_string(&path).unwrap());
            let items = split(&toks).unwrap_or_else(|| panic!("{} cannot be cut", path.display()));
            let mut at = 0;
            for item in &items {
                while toks[at].kind == TokKind::Semi {
                    at += 1;
                }
                assert_eq!(item.start, at, "{}: gap in front of '{}'", path.display(), item.name);
                assert!(item.start < item.end && item.body <= item.end);
                at = item.end;
            }
            assert!(toks[at..].iter().all(|t| matches!(t.kind, TokKind::Semi | TokKind::Eof)), "{}", path.display());
            // Alone, a file does not know the generics of other modules and may not parse.
            let mut dg = Diags::new("test", "");
            let prog = crate::parser::parse(&toks, &mut dg);
            if dg.has_errors() {
                continue;
            }
            compared += 1;
            let parsed: Vec<_> = prog.funcs.iter().filter(|f| !f.name.contains("__")).map(|f| f.name.clone()).collect();
            let plain = |i: &&Item| i.kind == Kind::Function && !i.name.contains("__");
            let cut: Vec<_> = items.iter().filter(plain).map(|i| i.name.clone()).collect();
            assert_eq!(parsed, cut, "{}", path.display());
        }
        assert!(compared > 500, "only {compared} files compared");
    }
}
