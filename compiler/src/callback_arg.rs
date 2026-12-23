// SPDX-License-Identifier: MPL-2.0
//! Is a call argument a function? Decided on the source text, before the parser runs: the methods
//! of `std.vecmethods` have common names (`map`, `find`, `count`), so the module is loaded only for
//! a call that passes a lambda or the name of a function of the same file (`prelude.rs`).
//! Twin: lib/firnc1/callbackarg.fi.

use crate::prelude::is_ident_byte;

/// Does the call whose `(` is at `open` pass a function?
pub(crate) fn passes_function(src: &[u8], open: usize) -> bool {
    let Some(call) = crate::prelude_format::split_args(src, open) else { return false };
    call.args.iter().any(|&(from, to)| {
        let arg = src[from..to].trim_ascii();
        arg.first() == Some(&b'|') || arg.iter().all(|c| is_ident_byte(*c)) && names_function(src, arg)
    })
}

/// `fn f(`, `fn f[T](`, a parameter or field `f: fn(..)`, `let f = |..|`.
fn names_function(src: &[u8], name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    src.windows(name.len()).enumerate().filter(|(_, w)| *w == name).any(|(at, _)| {
        let (before, after) = (&src[..at], &src[at + name.len()..]);
        if before.ends_with(b"fn ") {
            return matches!(after.first(), Some(b'(' | b'['));
        }
        let whole = !before.last().is_some_and(|c| is_ident_byte(*c));
        let bound = before.ends_with(b"let ") && after.starts_with(b" = |");
        whole && (bound || after.starts_with(b": fn("))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passes(src: &str) -> bool {
        passes_function(src.as_bytes(), src.find(".m(").unwrap() + 2)
    }

    #[test]
    fn lambdas_and_function_names() {
        assert!(passes("v.m(|x| x)"));
        assert!(passes("v.m(0, |a, x| a + x)"));
        assert!(passes("fn twice(x: i32) {}\nv.m(twice)"));
        assert!(passes("fn id[T](x: T) {}\nv.m( id )"));
        assert!(passes("fn g(cb: fn(i32)) { v.m(cb) }"));
        assert!(passes("let add = |x: i32| x\nv.m(1, add)"));
    }

    #[test]
    fn other_arguments() {
        assert!(!passes("v.m()"));
        assert!(!passes("v.m(a | b)"));
        assert!(!passes("v.m(\"|x|\")"));
        assert!(!passes("fn twice_more(x: i32) {}\nlet twice = 2\nv.m(twice)"));
        assert!(!passes("fn twice(x: i32) {}\nv.m(twice(1))"));
    }
}
