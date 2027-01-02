// SPDX-License-Identifier: MPL-2.0
//! Attributes in front of a declaration that takes none stay with the parser and go to the next
//! `fn` or `struct`. A partial program must therefore keep both ends.

use super::split::{Item, Kind};
use crate::lexer::{TokKind, Token};

/// Pins every declaration attributes pass through or end up at.
pub(super) fn pin(items: &mut [Item], toks: &[Token]) {
    let mut is_carrying = false;
    for item in items {
        // An `impl` block does not accept them at all.
        if matches!(item.kind, Kind::Method | Kind::ImplPart) {
            is_carrying = false;
            continue;
        }
        let has_own = toks[item.start].kind == TokKind::Hash;
        if takes_attributes(item, toks) {
            item.pinned = is_carrying;
            is_carrying = false;
        } else {
            is_carrying |= has_own;
            item.pinned = is_carrying;
        }
    }
}

fn takes_attributes(item: &Item, toks: &[Token]) -> bool {
    match item.kind {
        Kind::Function | Kind::GenericFunction => true,
        Kind::Type => {
            let word = toks[item.start..item.end].iter().map(|t| &t.kind);
            let declares = |k: &&TokKind| matches!(k, TokKind::KwStruct | TokKind::KwEnum | TokKind::KwError);
            word.clone().find(declares) == Some(&TokKind::KwStruct)
        }
        _ => false,
    }
}
