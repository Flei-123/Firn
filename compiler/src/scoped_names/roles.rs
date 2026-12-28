// SPDX-License-Identifier: MPL-2.0
//! What an identifier token stands for, judged from the tokens alone: a local
//! value, the name of a member, or a name that may mean a declaration.

use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Binds a local value, or refers to one.
    Local,
    /// Field, variant, method or a name behind `.` / `::`.
    Member,
    /// May name a declaration of this or of another module.
    Plain,
}

pub(super) fn ident_at(toks: &[Token], i: usize) -> Option<&str> {
    match toks.get(i).map(|t| &t.kind) {
        Some(TokKind::Ident(n)) => Some(n),
        _ => None,
    }
}

fn kind_at(toks: &[Token], i: usize) -> Option<&TokKind> {
    toks.get(i).map(|t| &t.kind)
}

/// `::` and `=>` are two tokens each; only adjacent ones count.
fn adjacent(toks: &[Token], i: usize) -> bool {
    match (toks.get(i), toks.get(i + 1)) {
        (Some(a), Some(b)) => a.span.line == b.span.line && a.span.col + a.span.len == b.span.col,
        _ => false,
    }
}

fn is_path_sep(toks: &[Token], i: usize) -> bool {
    kind_at(toks, i) == Some(&TokKind::Colon) && kind_at(toks, i + 1) == Some(&TokKind::Colon) && adjacent(toks, i)
}

pub(super) fn follows_dot_or_path(toks: &[Token], i: usize) -> bool {
    i >= 1 && (kind_at(toks, i - 1) == Some(&TokKind::Dot) || (i >= 2 && is_path_sep(toks, i - 2)))
}

/// Walks the tokens of one file and keeps the block scopes of its locals.
struct Scanner<'a> {
    toks: &'a [Token],
    scopes: Vec<HashSet<&'a str>>,
    /// parameters, loop and pattern names that belong to the next block
    pending: Vec<&'a str>,
    /// the next block is the body of an `enum`
    enum_ahead: bool,
    /// block depth of the body of the `enum` being read
    enum_depth: Option<usize>,
    paren_depth: u32,
    roles: Vec<Role>,
    fstrings: HashMap<(u32, u32), HashSet<String>>,
}

pub(super) struct Scan {
    pub(super) roles: Vec<Role>,
    /// (line, column) of an f-string -> the locals in scope there
    pub(super) fstrings: HashMap<(u32, u32), HashSet<String>>,
}

/// `outer` are locals bound outside these tokens (the fragment of an f-string).
pub(super) fn scan<'a>(toks: &'a [Token], outer: &'a HashSet<String>) -> Scan {
    let mut s = Scanner {
        toks,
        scopes: vec![outer.iter().map(String::as_str).collect()],
        pending: Vec::new(),
        enum_ahead: false,
        enum_depth: None,
        paren_depth: 0,
        roles: vec![Role::Plain; toks.len()],
        fstrings: HashMap::default(),
    };
    for i in 0..toks.len() {
        s.step(i);
    }
    Scan { roles: s.roles, fstrings: s.fstrings }
}

impl<'a> Scanner<'a> {
    fn step(&mut self, i: usize) {
        match &self.toks[i].kind {
            TokKind::LBrace => self.open(),
            TokKind::RBrace => self.close(),
            TokKind::LParen => self.paren_depth += 1,
            TokKind::RParen => self.paren_depth = self.paren_depth.saturating_sub(1),
            TokKind::KwLet | TokKind::KwVar => self.let_binders(i),
            TokKind::KwEnum => self.enum_ahead = true,
            TokKind::PassedBody => self.pending.clear(),
            TokKind::KwFor => self.for_binders(i),
            TokKind::KwFn => {
                self.fn_params(i);
                if i > 0 && kind_at(self.toks, i - 1) == Some(&TokKind::KwExtern) {
                    self.pending.clear(); // no block sees its parameters
                }
            }
            TokKind::KwCatch => self.catch_binder(i),
            TokKind::Assign if kind_at(self.toks, i + 1) == Some(&TokKind::Gt) && adjacent(self.toks, i) => {
                self.arm_binders(i)
            }
            TokKind::Ident(n) => self.classify(i, n),
            TokKind::FStr(_) => self.note_fstring(i),
            _ => {}
        }
    }

    fn note_fstring(&mut self, i: usize) {
        let visible = self.scopes.iter().flatten().map(|n| n.to_string()).collect();
        let span = self.toks[i].span;
        self.fstrings.insert((span.line, span.col), visible);
    }

    fn open(&mut self) {
        let mut scope: HashSet<&'a str> = HashSet::default();
        scope.extend(self.pending.drain(..));
        self.scopes.push(scope);
        if std::mem::take(&mut self.enum_ahead) && self.enum_depth.is_none() {
            self.enum_depth = Some(self.scopes.len());
        }
    }

    fn close(&mut self) {
        if self.enum_depth == Some(self.scopes.len()) {
            self.enum_depth = None;
        }
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn bind(&mut self, i: usize, pending: bool) {
        let toks = self.toks;
        let Some(name) = ident_at(toks, i) else { return };
        self.roles[i] = Role::Local;
        if pending {
            self.pending.push(name);
        } else if let Some(top) = self.scopes.last_mut() {
            top.insert(name);
        }
    }

    /// `let a`, `var (a, b)`: every name up to the type or the value.
    fn let_binders(&mut self, at: usize) {
        for i in at + 1..self.toks.len() {
            match self.toks[i].kind {
                TokKind::Assign | TokKind::Colon => break,
                TokKind::Ident(_) if kind_at(self.toks, i + 1) != Some(&TokKind::LBrace) => self.bind(i, false),
                _ if self.toks[i].span.line != self.toks[at].span.line => break,
                _ => {}
            }
        }
    }

    fn for_binders(&mut self, at: usize) {
        for i in at + 1..self.toks.len() {
            match self.toks[i].kind {
                TokKind::KwIn | TokKind::LBrace => break,
                TokKind::Ident(_) => self.bind(i, true),
                _ => {}
            }
        }
    }

    /// The parameters of a function, method or lambda: `name:` at depth one.
    fn fn_params(&mut self, at: usize) {
        let mut brackets = 0i32;
        let mut parens = 0i32;
        for i in at + 1..self.toks.len() {
            match self.toks[i].kind {
                TokKind::LBracket => brackets += 1,
                TokKind::RBracket => brackets -= 1,
                TokKind::LParen => parens += 1,
                TokKind::RParen => {
                    parens -= 1;
                    if parens == 0 && brackets == 0 {
                        break;
                    }
                }
                TokKind::Ident(_) if parens == 1 && brackets == 0 => {
                    if kind_at(self.toks, i + 1) == Some(&TokKind::Colon) && !is_path_sep(self.toks, i + 1) {
                        self.bind(i, true);
                    }
                }
                TokKind::LBrace | TokKind::Eof => break,
                _ => {}
            }
        }
    }

    fn catch_binder(&mut self, at: usize) {
        if kind_at(self.toks, at + 1) == Some(&TokKind::Pipe) {
            self.bind(at + 2, false);
        }
    }

    /// `Shape::Dot(p) =>`: the names the pattern in front of the arrow binds.
    fn arm_binders(&mut self, arrow: usize) {
        let line = self.toks[arrow].span.line;
        let into_block = kind_at(self.toks, arrow + 2) == Some(&TokKind::LBrace);
        for i in (0..arrow).rev() {
            if self.toks[i].span.line != line || matches!(self.toks[i].kind, TokKind::RBrace) {
                break;
            }
            let ends_binding = i + 1 == arrow
                || matches!(kind_at(self.toks, i + 1), Some(TokKind::Comma | TokKind::RParen | TokKind::RBrace));
            if ends_binding && !follows_dot_or_path(self.toks, i) {
                self.bind(i, into_block);
            }
        }
    }

    fn classify(&mut self, i: usize, name: &str) {
        if self.roles[i] == Role::Local {
            return;
        }
        if follows_dot_or_path(self.toks, i) || self.is_member_declaration(i) {
            self.roles[i] = Role::Member;
        } else if self.scopes.iter().any(|s| s.contains(name)) {
            self.roles[i] = Role::Local;
        }
    }

    fn is_member_declaration(&self, i: usize) -> bool {
        let field = kind_at(self.toks, i + 1) == Some(&TokKind::Colon) && !is_path_sep(self.toks, i + 1);
        let method = i >= 1 && kind_at(self.toks, i - 1) == Some(&TokKind::KwFn) && self.scopes.len() > 1;
        let variant = self.enum_depth == Some(self.scopes.len()) && self.paren_depth == 0;
        field || method || variant
    }
}
