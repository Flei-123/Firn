// SPDX-License-Identifier: MPL-2.0
//! The declarations of the program as they are now: those of an unchanged file
//! from the last full check, those of an edited one from its new text.

use super::names;
use super::split::{Item, Kind};
use super::state::{Place, State};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};
use std::rc::Rc;

/// What became of a declaration of an edited file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    None,
    /// only the body differs, or the place of a token
    Body,
    /// what other declarations see of it
    Head,
    New,
}

/// An edited file, cut into its declarations.
pub(super) struct Edit {
    pub toks: Rc<Vec<Token>>,
    pub items: Vec<Item>,
    pub changes: Vec<Change>,
    /// where the declarations of the last full check are now
    pub now: Vec<Option<u32>>,
    /// Syntax errors: the file is not cut, and the run only finds these errors.
    pub is_broken: bool,
}

impl Edit {
    pub fn broken(toks: Rc<Vec<Token>>) -> Edit {
        Edit { toks, items: Vec::new(), changes: Vec::new(), now: Vec::new(), is_broken: true }
    }
}

pub(super) struct View {
    pub state: Rc<State>,
    pub edits: HashMap<u32, Edit>,
}

impl View {
    pub fn file_count(&self) -> u32 {
        self.state.files.len() as u32
    }

    pub fn item_count(&self, file: u32) -> u32 {
        match self.edits.get(&file) {
            Some(edit) => edit.items.len() as u32,
            None => self.state.files[file as usize].items.len() as u32,
        }
    }

    pub fn kind(&self, at: Place) -> Kind {
        match self.edits.get(&at.file) {
            Some(edit) => edit.items[at.item as usize].kind,
            None => self.state.item(at).kind,
        }
    }

    pub fn name(&self, at: Place) -> &str {
        match self.edits.get(&at.file) {
            Some(edit) => &edit.items[at.item as usize].name,
            None => self.state.name(self.state.item(at)),
        }
    }

    /// `const fn`?
    pub fn is_evaluated(&self, at: Place) -> bool {
        match self.edits.get(&at.file) {
            Some(edit) => edit.items[at.item as usize].evaluated,
            None => self.state.item(at).evaluated,
        }
    }

    /// See `carried.rs`.
    pub fn is_pinned(&self, at: Place) -> bool {
        match self.edits.get(&at.file) {
            Some(edit) => edit.items[at.item as usize].pinned,
            None => self.state.item(at).pinned,
        }
    }

    /// Does it take much time to read, for a constant?
    pub fn is_long(&self, at: Place) -> bool {
        const LONG: usize = 256;
        match self.edits.get(&at.file) {
            Some(edit) => {
                let item = &edit.items[at.item as usize];
                item.end - item.start > LONG
            }
            // A token takes about five bytes.
            None => self.state.item(at).size() > 5 * LONG,
        }
    }

    /// Appends the tokens up to the body; `None` for a damaged state.
    pub fn head(&self, at: Place, out: &mut Vec<Token>) -> Option<()> {
        match self.edits.get(&at.file) {
            Some(edit) => {
                let item = &edit.items[at.item as usize];
                out.extend_from_slice(edit.toks.get(item.start..item.body)?);
                Some(())
            }
            None => self.state.head(self.state.item(at), at.file, out),
        }
    }

    pub fn body(&self, at: Place, out: &mut Vec<Token>) -> Option<()> {
        match self.edits.get(&at.file) {
            Some(edit) => {
                let item = &edit.items[at.item as usize];
                out.extend_from_slice(edit.toks.get(item.body..item.end)?);
                Some(())
            }
            None => self.state.body(self.state.item(at), at.file, out),
        }
    }

    pub fn has_body(&self, at: Place) -> bool {
        match self.edits.get(&at.file) {
            Some(edit) => {
                let item = &edit.items[at.item as usize];
                item.body < item.end
            }
            None => self.state.has_body(self.state.item(at)),
        }
    }

    /// Where a declaration of the last full check is now.
    pub fn now(&self, before: Place) -> Option<Place> {
        match self.edits.get(&before.file) {
            Some(edit) => Some(Place { file: before.file, item: (*edit.now.get(before.item as usize)?)? }),
            None => Some(before),
        }
    }

    /// The line a declaration starts in.
    pub fn line(&self, at: Place) -> u32 {
        match self.edits.get(&at.file) {
            Some(edit) => edit.toks[edit.items[at.item as usize].start].span.line,
            None => self.state.item(at).line,
        }
    }

    /// The other way round.
    pub fn before(&self, now: Place) -> Option<Place> {
        match self.edits.get(&now.file) {
            Some(edit) => {
                let item = edit.now.iter().position(|&n| n == Some(now.item))?;
                Some(Place { file: now.file, item: item as u32 })
            }
            None => Some(now),
        }
    }

    /// The declaration that covers a place in the text.
    pub fn at(&self, span: Span) -> Option<Place> {
        let place = (span.line, span.col);
        let behind = match self.edits.get(&span.file) {
            Some(edit) => {
                let start = |i: &Item| (edit.toks[i.start].span.line, edit.toks[i.start].span.col);
                edit.items.partition_point(|i| start(i) <= place)
            }
            None => self.state.files.get(span.file as usize)?.items.partition_point(|i| (i.line, i.col) <= place),
        };
        Some(Place { file: span.file, item: behind.checked_sub(1)? as u32 })
    }

    /// The declarations that use one of `names`.
    pub fn mentions(&self, names: &HashSet<String>) -> Option<Vec<Place>> {
        let numbers = self.state.numbers_of(names);
        let mut out = Vec::new();
        for file in 0..self.file_count() {
            for at in self.places(file) {
                let is_one = match self.edits.get(&file) {
                    Some(edit) => {
                        let item = &edit.items[at.item as usize];
                        let mut found = false;
                        names::each(&edit.toks[item.start..item.end], &mut |_, name| found |= names.contains(name));
                        found
                    }
                    None => self.state.mentions(self.state.item(at), names, &numbers)?,
                };
                if is_one {
                    out.push(at);
                }
            }
        }
        Some(out)
    }

    pub fn end_of_file(&self, file: u32) -> Token {
        let last = self.edits.get(&file).and_then(|e| e.toks.last().cloned());
        let nowhere = Token { kind: TokKind::Eof, span: Span::in_file(file, 1, 1, 1), char_literal: false };
        last.unwrap_or(nowhere)
    }

    pub fn places(&self, file: u32) -> impl Iterator<Item = Place> {
        (0..self.item_count(file)).map(move |item| Place { file, item })
    }
}
