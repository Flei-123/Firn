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

#[cfg(test)]
mod tests {
    use super::tests_membership;

    #[test]
    fn only_the_operator_counts() {
        assert!(tests_membership(b"if x in v {}"));
        assert!(tests_membership(b"let s = f\"{a in b}\""));
        assert!(tests_membership(b"impl A for B { fn f() { a in b } }"));
        assert!(!tests_membership(b"for x in v { } // a in b"));
        assert!(!tests_membership(b"let s = \"a in b\" ; let y = [x for x in v]"));
    }
}
