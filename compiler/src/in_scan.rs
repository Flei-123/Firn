// SPDX-License-Identifier: MPL-2.0
//! r677: does a source use the operator `in`? The automatic imports are decided
//! on the text, and `x in v` names no method. The `in` of a `for` does not
//! count. A false "yes" only imports a module that stays unused.
//!
//! Twin: lib/firnc1/inscan.fi.

pub(crate) fn tests_membership(b: &[u8]) -> bool {
    let mut open_for = 0usize;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        // the holes of an f-string are code, so its text is scanned as well
        let skipped_quote = c == b'\'' || (c == b'"' && (i == 0 || b[i - 1] != b'f'));
        if b[i..].starts_with(b"//") {
            i = b[i..].iter().position(|&x| x == b'\n').map_or(b.len(), |n| i + n);
        } else if skipped_quote {
            i = crate::prelude::skip_quoted(b, i, c);
        } else if is_word(c) {
            let end = b[i..].iter().position(|&x| !is_word(x)).map_or(b.len(), |n| i + n);
            match &b[i..end] {
                b"for" => open_for += 1,
                b"in" if open_for == 0 => return true,
                b"in" => open_for -= 1,
                _ => {}
            }
            i = end;
        } else {
            // `impl I for T {`: that `for` has no `in`
            if c == b'{' {
                open_for = 0;
            }
            i += 1;
        }
    }
    false
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Methods and names that need `std.iter`; adapters that `Vec` has itself (`map`,
/// `filter`) come with them through the chain that starts it.
const CHAIN_STARTS: [&[u8]; 11] = [
    b"iter", b"chunks", b"windows", b"enumerate", b"zip", b"rev", b"step_by", b"flat_map", b"chain",
    b"take_while", b"skip_while",
];
const ITERATOR_NAME: &[u8] = b"Iterator";

const HASHED_TYPES: [&[u8]; 5] = [b"Map", b"Set", b"Dict", b"BMap", b"BSet"];

/// Does a source name a hashed collection and walk something? Then `std.mapiter` is loaded.
pub(crate) fn walks_hashed(b: &[u8]) -> bool {
    b.split(|&c| !is_word(c)).any(|w| HASHED_TYPES.contains(&w)) && (walks_a_value(b) || starts_chain(b))
}

/// Is there a `for` over a value (a head without `..`)? Counting loops need nothing.
fn walks_a_value(b: &[u8]) -> bool {
    let mut lines = b.split(|&c| c == b'\n').map(|l| l.trim_ascii_start());
    lines.any(|l| {
        let l = l.split(|&c| c == b'{').next().unwrap_or(l);
        let head = l.windows(4).position(|w| w == b" in ");
        l.starts_with(b"for ") && head.is_some_and(|at| !l[at..].windows(2).any(|w| w == b".."))
    })
}

/// Does a source start a chain (`v.iter()`, `(a..b).rev()`) or declare an `Iterator`?
pub(crate) fn starts_chain(b: &[u8]) -> bool {
    // one entry per open parenthesis: does it hold a range?
    let mut parens: Vec<bool> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let skipped_quote = c == b'\'' || (c == b'"' && (i == 0 || b[i - 1] != b'f'));
        if b[i..].starts_with(b"//") {
            i = b[i..].iter().position(|&x| x == b'\n').map_or(b.len(), |n| i + n);
        } else if skipped_quote {
            i = crate::prelude::skip_quoted(b, i, c);
        } else if is_word(c) {
            let end = b[i..].iter().position(|&x| !is_word(x)).map_or(b.len(), |n| i + n);
            let word = &b[i..end];
            let method = i > 0 && b[i - 1] == b'.' && b.get(end) == Some(&b'(');
            if word == ITERATOR_NAME || (method && CHAIN_STARTS.contains(&word)) {
                return true;
            }
            i = end;
        } else {
            if c == b'(' {
                parens.push(false);
            } else if c == b')' && parens.pop() == Some(true) && b.get(i + 1) == Some(&b'.') {
                return true;
            } else if b[i..].starts_with(b"..") {
                if let Some(range) = parens.last_mut() {
                    *range = true;
                }
                i += 1;
            }
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{starts_chain, tests_membership};

    #[test]
    fn only_element_loops_load_the_hashed_walk() {
        assert!(super::walks_hashed(b"var m: Map[u32, u32]\n    for k in m {}"));
        assert!(!super::walks_hashed(b"var m: Map[u32, u32]\n    for i in 0..3 {}"));
    }

    #[test]
    fn chains_are_seen() {
        assert!(starts_chain(b"let w = v.iter().map(f)"));
        assert!(starts_chain(b"for i in (0..3).rev() {}"));
        assert!(starts_chain(b"impl Iterator for Nat {}"));
        assert!(!starts_chain(b"for i in (0)..3 { a.map(f) } // v.iter()"));
    }

    #[test]
    fn only_the_operator_counts() {
        assert!(tests_membership(b"if x in v {}"));
        assert!(tests_membership(b"let s = f\"{a in b}\""));
        assert!(tests_membership(b"impl A for B { fn f() { a in b } }"));
        assert!(!tests_membership(b"for x in v { } // a in b"));
        assert!(!tests_membership(b"let s = \"a in b\" ; let y = [x for x in v]"));
    }
}
