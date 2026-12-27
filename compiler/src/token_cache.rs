// SPDX-License-Identifier: MPL-2.0
//! Token streams of error-free lexer runs. Every source file is read up to
//! three times per compilation (import scan, GC runtime search, parse); the
//! second and third time are a lookup.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// Lexing scales badly beyond this: the threads then fight over the allocator.
const MAX_WORKERS: usize = 8;

struct Lexed {
    file: u32,
    len: usize,
    hash: u64,
    tokens: Vec<Token>,
}

fn lex_one(file: u32, src: &str) -> Option<Lexed> {
    let mut dg = Diags::new("<lex-ahead>", src);
    let tokens = lex_file(src, file, &mut dg);
    (dg.count() == 0).then(|| Lexed { file, len: src.len(), hash: content_hash(src), tokens })
}

/// Lexes `(file id, source)` pairs on several threads and caches the results.
/// Purely a head start: a file that is missing here or has errors is lexed by
/// `lex_file_cached` as usual, which also reports its diagnostics.
pub fn prefetch(files: &[(u32, String)]) {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = cores.min(MAX_WORKERS).min(files.len());
    if workers < 2 {
        return;
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((file, src)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.extend(lex_one(*file, src));
        }
        done
    };
    let lexed: Vec<Lexed> = std::thread::scope(|sc| {
        let handles: Vec<_> = (0..workers).map(|_| sc.spawn(work)).collect();
        // A panicking worker only loses its head start; the normal path lexes
        // the same file again and fails there, on the main thread.
        handles.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
    });
    for l in lexed {
        insert(l.file, l.len, l.hash, Rc::new(l.tokens));
    }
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
    fn prefetch_matches_serial_lexing_and_skips_broken_files() {
        let mut files: Vec<(u32, String)> = (0..40).map(|i| (i, source(i))).collect();
        files.push((40, "fn x() { \"open".to_string()));
        prefetch(&files);
        for (i, src) in &files[..40] {
            let serial = lex_file(src, *i, &mut Diags::new("test", src));
            assert_eq!(format!("{:?}", serial), format!("{:?}", cached(*i, src)));
        }
        let mut dg = Diags::new("test", &files[40].1);
        lex_file_cached(&files[40].1, 40, &mut dg);
        assert!(dg.count() > 0);
    }
}
