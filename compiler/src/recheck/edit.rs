// SPDX-License-Identifier: MPL-2.0
//! Compares an edited file with the one of the last full check, declaration by
//! declaration, and says what a partial check can follow.

use super::split::{Item, Kind};
use super::state::{State, StoredItem};
use super::view::{Change, Edit};
use crate::fx::HashMap;
use crate::lexer::{TokKind, Token};
use std::collections::VecDeque;
use std::rc::Rc;

/// Why only a full check can answer.
pub(super) type Full = &'static str;

const MOVED_ATTRIBUTE: Full = "an attribute went to another declaration";

/// Attributes that only the function itself and its callers care about. All others (a link name,
/// a machine, an interrupt, ...) are rules over the whole program.
const LOCAL_ATTRIBUTES: [&str; 10] = [
    "must_consume",
    "no_gc",
    "deprecated",
    "inline",
    "no_inline",
    "allow_escape",
    "allow_fp",
    "constant_time",
    "unwinds",
    "hot",
];

type Key<'a> = (Kind, &'a str, &'a str);

/// `items` are those of `toks`, the new text of file number `file`.
pub(super) fn compare(state: &State, file: u32, toks: Rc<Vec<Token>>, items: Vec<Item>) -> Result<Edit, Full> {
    let stored = &state.files[file as usize].items;
    let mut open: HashMap<Key, VecDeque<u32>> = HashMap::default();
    for (i, item) in stored.iter().enumerate() {
        open.entry((item.kind, state.owner(item), state.name(item))).or_default().push_back(i as u32);
    }
    let mut now = vec![None; stored.len()];
    let mut changes = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let before = open.get_mut(&(item.kind, item.owner.as_str(), item.name.as_str())).and_then(VecDeque::pop_front);
        let change = match before {
            Some(b) => {
                now[b as usize] = Some(i as u32);
                difference(state, &stored[b as usize], item, &toks).ok_or("the stored state is damaged")?
            }
            None => Change::New,
        };
        follow(item, change, &toks)?;
        if item.pinned != before.is_some_and(|b| stored[b as usize].pinned) {
            return Err(MOVED_ATTRIBUTE);
        }
        changes.push(change);
    }
    for (item, _) in stored.iter().zip(&now).filter(|(_, now)| now.is_none()) {
        if item.pinned {
            return Err(MOVED_ATTRIBUTE);
        }
        if item.kind != Kind::Function || item.evaluated {
            return Err("a declaration other than a function is gone");
        }
    }
    Ok(Edit { toks, items, changes, now, is_broken: false })
}

fn difference(state: &State, before: &StoredItem, item: &Item, toks: &[Token]) -> Option<Change> {
    let mut old = Vec::new();
    state.head(before, 0, &mut old)?;
    let body = old.len();
    state.body(before, 0, &mut old)?;
    let new = &toks[item.start..item.end];
    let same_kind = |(a, b): (&Token, &Token)| a.kind == b.kind && a.char_literal == b.char_literal;
    let head_is_same = body == item.body - item.start && old[..body].iter().zip(new).all(same_kind);
    if !head_is_same {
        return Some(Change::Head);
    }
    if old.len() != new.len() || !old.iter().zip(new).all(same_kind) {
        return Some(Change::Body);
    }
    // Messages show places, so a function that only looks different is checked again, too.
    let place = |t: &Token, first: &Token| (t.span.line - first.span.line, t.span.col, t.span.len);
    let same_place = old.iter().zip(new).all(|(a, b)| place(a, &old[0]) == place(b, &new[0]));
    let is_function = matches!(item.kind, Kind::Function | Kind::GenericFunction | Kind::Method);
    Some(if same_place || !is_function { Change::None } else { Change::Body })
}

/// Can the plan follow this change?
fn follow(item: &Item, change: Change, toks: &[Token]) -> Result<(), Full> {
    if change == Change::None {
        return Ok(());
    }
    if item.evaluated {
        return Err("a const fn changed: constants are computed with it");
    }
    match (item.kind, change) {
        (Kind::Function, Change::Body) | (Kind::GenericFunction | Kind::Method | Kind::Static, Change::Body) => Ok(()),
        (Kind::Function, _) if attributes(&toks[item.start..item.body]).all(|a| LOCAL_ATTRIBUTES.contains(&a)) => Ok(()),
        (Kind::Function, _) => Err("a function with an attribute for the whole program changed its head"),
        (Kind::GenericFunction, _) => Err("a generic function changed its head"),
        (Kind::Method, _) => Err("the methods of a type changed"),
        _ => Err("a declaration other than a function changed"),
    }
}

fn attributes(head: &[Token]) -> impl Iterator<Item = &str> {
    head.windows(3).filter_map(|w| match (&w[0].kind, &w[1].kind, &w[2].kind) {
        (TokKind::Hash, TokKind::LBracket, TokKind::Ident(name)) => Some(name.as_str()),
        _ => None,
    })
}
