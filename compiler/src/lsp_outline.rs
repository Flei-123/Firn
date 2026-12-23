// SPDX-License-Identifier: MPL-2.0
//! The declarations of one file, read from its tokens. Tokens instead of the
//! syntax tree: the outline must survive a half-typed line, and `impl`,
//! `enum` and generic templates keep their source form here.

use crate::diag::Diags;
use crate::lexer::{self, TokKind, Token};

/// Longest signature read over several lines.
const SIGNATURE_LINES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclKind {
    Function,
    Method,
    Struct,
    Enum,
    Field,
    Variant,
    Constant,
    Static,
    Impl,
    Interface,
}

#[derive(Clone, Debug)]
pub struct Decl {
    pub name: String,
    pub kind: DeclKind,
    /// 1-based, position of the name.
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    /// The source text of the header: `fn f(a: i32) -> i32`, `x: u64`.
    pub signature: String,
    pub children: Vec<Decl>,
}

pub fn outline(src: &str) -> Vec<Decl> {
    let mut dg = Diags::new("<lsp>", src);
    let toks = lexer::lex(src, &mut dg);
    let lines: Vec<&str> = src.lines().collect();
    Reader { toks: &toks, lines: &lines, at: 0 }.items(false)
}

struct Reader<'a> {
    toks: &'a [Token],
    lines: &'a [&'a str],
    at: usize,
}

impl Reader<'_> {
    fn kind(&self, i: usize) -> &TokKind {
        self.toks.get(i).map(|t| &t.kind).unwrap_or(&TokKind::Eof)
    }

    fn ident(&self, i: usize) -> Option<&str> {
        match self.kind(i) {
            TokKind::Ident(n) => Some(n),
            _ => None,
        }
    }

    /// Declarations up to the closing brace of this level (`nested`) or the end.
    fn items(&mut self, nested: bool) -> Vec<Decl> {
        let mut out = Vec::new();
        while self.at < self.toks.len() {
            match self.kind(self.at) {
                TokKind::Eof => break,
                TokKind::RBrace if nested => break,
                TokKind::LBrace => {
                    self.skip_block();
                }
                TokKind::KwFn => out.extend(self.function(nested)),
                TokKind::KwStruct => out.extend(self.container(DeclKind::Struct)),
                TokKind::KwEnum => out.extend(self.container(DeclKind::Enum)),
                TokKind::KwConst => out.extend(self.value(DeclKind::Constant)),
                TokKind::KwStatic => out.extend(self.value(DeclKind::Static)),
                TokKind::Ident(w) if w == "impl" => out.extend(self.block_of_functions(DeclKind::Impl)),
                TokKind::Ident(w) if w == "interface" => out.extend(self.block_of_functions(DeclKind::Interface)),
                _ => self.at += 1,
            }
        }
        out
    }

    /// Moves past the block that opens at the cursor; answers its last line.
    fn skip_block(&mut self) -> u32 {
        let mut depth = 0usize;
        while self.at < self.toks.len() {
            let line = self.toks[self.at].span.line;
            match self.kind(self.at) {
                TokKind::LBrace => depth += 1,
                TokKind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.at += 1;
            if depth == 0 {
                return line;
            }
        }
        self.lines.len() as u32
    }

    /// Moves to the `{` of this header. False: a header without a body.
    fn seek_body(&mut self) -> bool {
        let mut nesting = 0i32;
        while self.at < self.toks.len() {
            match self.kind(self.at) {
                TokKind::LBrace if nesting == 0 => return true,
                TokKind::LParen | TokKind::LBracket => nesting += 1,
                TokKind::RParen | TokKind::RBracket => nesting -= 1,
                TokKind::KwFn | TokKind::RBrace | TokKind::Eof if nesting == 0 => return false,
                _ => {}
            }
            self.at += 1;
        }
        false
    }

    fn header(&self, keyword: &Token) -> String {
        let first = keyword.span.line.saturating_sub(1) as usize;
        let mut text = String::new();
        for (k, line) in self.lines.iter().skip(first).take(SIGNATURE_LINES).enumerate() {
            let skip = if k == 0 { keyword.span.col.saturating_sub(1) as usize } else { 0 };
            let piece: String = line.chars().skip(skip).collect();
            let end = piece.find('{');
            let part = piece[..end.unwrap_or(piece.len())].trim();
            if !text.is_empty() && !part.is_empty() && !text.ends_with('(') && !part.starts_with(')') {
                text.push(' ');
            }
            text.push_str(part);
            // A header without a body ends with its line.
            if end.is_some() || text.matches('(').count() == text.matches(')').count() {
                break;
            }
        }
        text
    }

    fn named(&self, name_at: usize, kind: DeclKind, signature: String) -> Option<Decl> {
        let name = self.ident(name_at)?.to_string();
        let span = self.toks[name_at].span;
        Some(Decl { name, kind, line: span.line, col: span.col, end_line: span.line, signature, children: Vec::new() })
    }

    fn function(&mut self, method: bool) -> Option<Decl> {
        let keyword = &self.toks[self.at];
        let kind = if method { DeclKind::Method } else { DeclKind::Function };
        let decl = self.named(self.at + 1, kind, self.header(keyword));
        self.at += 1;
        // `extern fn` and interface methods have no body.
        let mut decl = decl?;
        if self.seek_body() {
            decl.end_line = self.skip_block();
        }
        Some(decl)
    }

    fn value(&mut self, kind: DeclKind) -> Option<Decl> {
        let keyword = &self.toks[self.at];
        self.at += 1;
        if self.kind(self.at) == &TokKind::KwMut {
            self.at += 1;
        }
        let text = self.lines.get(keyword.span.line.saturating_sub(1) as usize).map(|l| l.trim().to_string());
        self.named(self.at, kind, text.unwrap_or_default())
    }

    /// `struct` with its fields, `enum` with its variants.
    fn container(&mut self, kind: DeclKind) -> Option<Decl> {
        let keyword = &self.toks[self.at];
        let decl = self.named(self.at + 1, kind, self.header(keyword));
        self.at += 1;
        let mut decl = decl?;
        if !self.seek_body() {
            return Some(decl);
        }
        let open = self.at;
        decl.end_line = self.skip_block();
        decl.children = self.members(open + 1, self.at.saturating_sub(1), kind);
        Some(decl)
    }

    fn members(&self, from: usize, to: usize, kind: DeclKind) -> Vec<Decl> {
        let mut out = Vec::new();
        let mut nesting = 0i32;
        for i in from..to {
            match self.kind(i) {
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => nesting += 1,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => nesting -= 1,
                TokKind::Ident(_) if nesting == 0 => {
                    let starts_member = i == from
                        || matches!(self.kind(i - 1), TokKind::Comma | TokKind::Semi)
                        || self.toks[i - 1].span.line < self.toks[i].span.line;
                    let is_field = self.kind(i + 1) == &TokKind::Colon;
                    if starts_member && (is_field || kind == DeclKind::Enum) {
                        let member = if kind == DeclKind::Enum { DeclKind::Variant } else { DeclKind::Field };
                        out.extend(self.named(i, member, self.member_text(i)));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn member_text(&self, i: usize) -> String {
        let span = self.toks[i].span;
        let line = self.lines.get(span.line.saturating_sub(1) as usize).copied().unwrap_or("");
        let rest: String = line.chars().skip(span.col.saturating_sub(1) as usize).collect();
        let code = rest.split("//").next().unwrap_or("");
        code[..member_end(code)].trim().to_string()
    }

    /// `impl[T] Name[T] {..}`, `impl Iface for Name {..}`, `interface Name {..}`.
    fn block_of_functions(&mut self, kind: DeclKind) -> Option<Decl> {
        let keyword = &self.toks[self.at];
        let signature = self.header(keyword);
        self.at += 1;
        let (mut name_at, mut nesting) = (None, 0i32);
        while self.at < self.toks.len() {
            match self.kind(self.at) {
                TokKind::LBrace if nesting == 0 => break,
                TokKind::LBracket => nesting += 1,
                TokKind::RBracket => nesting -= 1,
                TokKind::KwFor => name_at = None,
                TokKind::Ident(w) if nesting == 0 && name_at.is_none() && w != "where" => name_at = Some(self.at),
                _ => {}
            }
            self.at += 1;
        }
        let mut decl = self.named(name_at?, kind, signature)?;
        self.at += 1;
        decl.children = self.items(true);
        decl.end_line = self.toks.get(self.at).map(|t| t.span.line).unwrap_or(decl.line);
        self.at += 1;
        Some(decl)
    }
}

/// Where a member ends in its line: at its own comma or at the closing brace of
/// the list. Commas inside brackets (`Map[str, i64]`) belong to the member.
fn member_end(code: &str) -> usize {
    let mut depth = 0i32;
    for (i, c) in code.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 || (depth == 0 && c == ',') {
            return i;
        }
    }
    code.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "struct P { name: str, age: i32 }\n\nenum C { Red, Green(i32) }\n\nimpl P {\n    fn greet(self, n: i64) -> str {\n        return self.name\n    }\n}\n\nconst MAX: u64 = 4\n\nfn main() {\n}\n";

    #[test]
    fn declarations_and_their_members() {
        let all = outline(SOURCE);
        let names: Vec<&str> = all.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["P", "C", "P", "MAX", "main"]);
        let fields: Vec<&str> = all[0].children.iter().map(|d| d.signature.as_str()).collect();
        assert_eq!(fields, vec!["name: str", "age: i32"]);
        let variants: Vec<&str> = all[1].children.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(variants, vec!["Red", "Green"]);
        assert_eq!(all[2].children[0].signature, "fn greet(self, n: i64) -> str");
        assert_eq!((all[2].kind, all[2].end_line), (DeclKind::Impl, 9));
    }

    #[test]
    fn generic_impl_and_wrapped_header() {
        let all = outline("impl[T] Vec[T] {\n    fn add(*mut self,\n        value: T) -> bool { return true }\n}\n");
        assert_eq!(all[0].name, "Vec");
        assert_eq!(all[0].children[0].signature, "fn add(*mut self, value: T) -> bool");
    }
}
