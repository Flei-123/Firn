// SPDX-License-Identifier: MPL-2.0
//! Token streams of error-free lexer runs. Every source file is read up to
//! three times per compilation (import scan, GC runtime search, parse); the
//! second and third time are a lookup.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use crate::diag::Diags;
use crate::fx::HashMap;
use crate::lexer::{lex_file, Token};

struct Entry {
    len: usize,
    hash: u64,
    tokens: Rc<Vec<Token>>,
}

thread_local! {
    // One entry per file id: new text replaces the old one, so a long-lived
    // process stays bounded by the module count. A fixed entry cap would be a
    // cliff: programs with more modules than the cap get lexed again per pass.
    static CACHE: RefCell<HashMap<u32, Entry>> = RefCell::new(HashMap::default());
}

fn content_hash(src: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    h.finish()
}

fn lookup(file: u32, len: usize, hash: u64) -> Option<Rc<Vec<Token>>> {
    CACHE.with(|c| {
        let c = c.borrow();
        let e = c.get(&file)?;
        (e.len == len && e.hash == hash).then(|| e.tokens.clone())
    })
}

fn insert(file: u32, len: usize, hash: u64, tokens: Rc<Vec<Token>>) {
    CACHE.with(|c| c.borrow_mut().insert(file, Entry { len, hash, tokens }));
}

/// `recheck/`: the next look at file number `file`, given without a text, finds these tokens.
pub(crate) fn preset(file: u32, tokens: Vec<Token>) {
    insert(file, 0, content_hash(""), Rc::new(tokens));
}

/// Like `lex_file`, but remembers error-free results. A run WITH errors is
/// never stored, so the real diagnostics still come out of the one real run.
pub fn lex_file_cached(src: &str, file: u32, dg: &mut Diags) -> Rc<Vec<Token>> {
    let hash = content_hash(src);
    if let Some(hit) = lookup(file, src.len(), hash) {
        return hit;
    }
    let before = dg.count();
    let tokens = Rc::new(lex_file(src, file, dg));
    if dg.count() == before {
        insert(file, src.len(), hash, tokens.clone());
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANY_FILES: u32 = 600;

    fn source(i: u32) -> String {
        format!("fn f{}() -> i32 {{ return {} }}\n", i, i)
    }

    fn cached(i: u32, src: &str) -> Rc<Vec<Token>> {
        lex_file_cached(src, i, &mut Diags::new("test", src))
    }

    #[test]
    fn programs_with_many_modules_are_lexed_once() {
        let first: Vec<_> = (0..MANY_FILES).map(|i| cached(i, &source(i))).collect();
        for (i, tokens) in (0..MANY_FILES).zip(&first) {
            assert!(Rc::ptr_eq(tokens, &cached(i, &source(i))));
        }
    }

    #[test]
    fn changed_text_is_lexed_again() {
        let old = cached(0, "fn a() {}\n");
        assert!(!Rc::ptr_eq(&old, &cached(0, "fn b() {}\n")));
    }

    #[test]
    fn runs_with_errors_are_not_stored() {
        let broken = "fn x() { \"open";
        for _ in 0..2 {
            let mut dg = Diags::new("test", broken);
            lex_file_cached(broken, 1, &mut dg);
            assert!(dg.count() > 0);
        }
    }
}
