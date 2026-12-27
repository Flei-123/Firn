// SPDX-License-Identifier: MPL-2.0
//! What one source file makes `modules::resolve` load without an `import`: method modules of
//! the library, the decoder of text loops and the runtime of the collector with its parts.
//!
//! `resolve` asks every question over all files. An edit that leaves the answers of its own
//! file alone therefore leaves the list of files alone, and `recheck/` relies on that.
//! A new question there belongs into `of` as well.

use crate::lexer::Token;
use crate::{gc, gcfree, prelude, strtype};

pub(crate) fn of(src: &str, toks: &[Token], is_library: bool) -> String {
    let mut out = format!("{:?}", prelude::tostr_in(src));
    let one = || std::iter::once(src);
    if !is_library {
        for module in prelude::needed_method_modules(one()) {
            out.push(' ');
            out.push_str(module);
        }
    }
    let answers = [
        ("kernel", prelude::is_kernel_source(src)),
        ("sequences", !is_library && prelude::walks_sequences(one())),
        ("gc", gc::source_needs_gc(toks)),
        ("allocerror", gc::source_has_allocerror(toks)),
        ("collections", gc::source_needs_collections(toks)),
        ("finalizer", gc::source_has_finalizer(toks)),
        ("threadwork", gc::source_has_thread_work(toks)),
        ("str", strtype::source_uses_str(toks)),
        ("threads", gcfree::source_uses_threads(toks)),
    ];
    for (question, _) in answers.iter().filter(|(_, yes)| *yes) {
        out.push(' ');
        out.push_str(question);
    }
    out
}

#[cfg(test)]
mod tests {
    fn of(src: &str) -> String {
        let toks = crate::lexer::lex(src, &mut crate::diag::Diags::new("", src));
        super::of(src, &toks, false)
    }

    #[test]
    fn a_new_demand_shows() {
        let plain = "fn main() -> i32 { return 1 }";
        assert_eq!(of(plain), of("fn main() -> i32 { return 1 + 2 }"));
        for src in [
            "fn main() -> i32 { let v = xs.map(f) return 1 }",
            "fn main() -> i32 { for c in text { } return 1 }",
            "gc class A { }",
            "fn main() -> i32 { let s = x.to_str() return 1 }",
        ] {
            assert_ne!(of(plain), of(src), "{src}");
        }
    }
}
