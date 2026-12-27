// SPDX-License-Identifier: MPL-2.0
//! What the names written in one file refer to, and the edit of its tokens.
//! The table outlives the pass: f-string holes are lexed only while parsing.

use super::roles::{self, Role};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};

#[derive(Default)]
pub(super) struct FileScope {
    /// bare name -> final name, where the two differ
    pub(super) bare: HashMap<String, String>,
    /// (import alias, name) -> what `alias.name` becomes
    pub(super) members: HashMap<(String, String), Member>,
    /// (line, column) of an f-string -> the locals its holes can see
    pub(super) fstrings: HashMap<(u32, u32), HashSet<String>>,
}

pub(super) struct Member {
    pub(super) name: String,
    /// `alias.` disappears; generic functions and structs keep it, because
    /// `modules.rs` checks the export there
    pub(super) joins: bool,
}

/// One edit: the identifier at `at` gets `name`, and the `drop` tokens in front
/// of it (`alias` and `.`) disappear.
struct Edit {
    at: usize,
    name: String,
    drop: usize,
}

impl FileScope {
    fn member(&self, toks: &[Token], roles: &[Role], at: usize) -> Option<Edit> {
        if at < 2 || toks[at - 1].kind != TokKind::Dot || roles[at - 2] != Role::Plain {
            return None;
        }
        let key = (roles::ident_at(toks, at - 2)?.to_string(), roles::ident_at(toks, at)?.to_string());
        let m = self.members.get(&key)?;
        // `alias.Box[..]` is a generic struct: the parser reads it with the alias
        let generic = matches!(toks.get(at + 1).map(|t| &t.kind), Some(TokKind::LBracket));
        let drop = if m.joins && !generic { 2 } else { 0 };
        Some(Edit { at, name: m.name.clone(), drop })
    }

    fn bare_edit(&self, toks: &[Token], at: usize) -> Option<Edit> {
        let name = self.bare.get(roles::ident_at(toks, at)?)?;
        Some(Edit { at, name: name.clone(), drop: 0 })
    }

    pub(super) fn rewrite(&self, toks: &mut Vec<Token>, roles: &[Role]) {
        let edits: Vec<Edit> = (0..toks.len())
            .filter_map(|i| match roles[i] {
                Role::Plain => self.bare_edit(toks, i),
                Role::Member => self.member(toks, roles, i),
                Role::Local => None,
            })
            .collect();
        // back to front: dropping tokens must not move the edits still to come
        for e in edits.into_iter().rev() {
            toks[e.at].kind = TokKind::Ident(e.name);
            toks[e.at].span = widened(toks[e.at - e.drop].span, toks[e.at].span);
            toks.drain(e.at - e.drop..e.at);
        }
    }
}

fn widened(from: Span, to: Span) -> Span {
    if from.line != to.line {
        return to;
    }
    Span { len: to.col + to.len - from.col, col: from.col, ..to }
}
