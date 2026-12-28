// SPDX-License-Identifier: MPL-2.0
//! What a source file makes `modules::resolve` load without an `import`: method modules of
//! the library, the decoder of text loops and the runtime of the collector with its parts.
//!
//! `resolve` asks whether any file has a demand. As long as an edit leaves the demands of all
//! files together alone, it leaves the list of files alone, and `recheck/` relies on that.
//! A new question there belongs into `of` as well.

use crate::lexer::Token;
use crate::prelude::{self, ToStr};
use crate::{gc, gcfree, strtype};

pub(crate) fn of(src: &str, toks: &[Token], is_root: bool, is_library: bool) -> Vec<&'static str> {
    let one = || std::iter::once(src);
    let mut out = match is_library {
        true => Vec::new(),
        false => prelude::needed_method_modules(one()),
    };
    let to_str = prelude::tostr_in(src);
    let has_thread_work = gc::source_has_thread_work(toks);
    let answers = [
        ("calls to_str", to_str == ToStr::Called),
        ("declares to_str", to_str == ToStr::Declared),
        ("kernel", prelude::is_kernel_source(src)),
        ("text loop", !is_library && prelude::walks_sequences(one())),
        ("collector", gc::source_needs_gc(toks)),
        ("allocation error", gc::source_has_allocerror(toks)),
        ("collections", gc::source_needs_collections(toks)),
        ("finalizer", is_root && gc::source_has_finalizer(toks)),
        ("thread work", has_thread_work),
        ("thread work of the root", is_root && has_thread_work),
        ("str", strtype::source_uses_str(toks)),
        ("threads", gcfree::source_uses_threads(toks)),
    ];
    out.extend(answers.iter().filter(|(_, yes)| *yes).map(|(question, _)| *question));
    out
}

#[cfg(test)]
mod tests {
    fn of(src: &str) -> Vec<&'static str> {
        let toks = crate::lexer::lex(src, &mut crate::diag::Diags::new("", src));
        super::of(src, &toks, true, false)
    }

    #[test]
    fn a_new_demand_shows() {
        let plain = "fn main() -> i32 { return 1 }";
        assert_eq!(of(plain), of("fn main() -> i32 { return 1 + 2 }"));
        for src in [
            "fn main() -> i32 { let v = xs.map(|x| x) return 1 }",
            "fn main() -> i32 { for c in text { } return 1 }",
            "gc class A { }",
            "fn main() -> i32 { let s = x.to_str() return 1 }",
        ] {
            assert_ne!(of(plain), of(src), "{src}");
        }
    }
}
