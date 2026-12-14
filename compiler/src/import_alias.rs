//! Names an `import` binds in one source, for the text scanners that run
//! before parsing (implicit method modules, prelude.rs).
//!
//! `proc.split(..)` with `import libc.proc` is a call into a module, not a
//! string method. Counting it pulled std.strmethods -> std.pystr -> std.io
//! into programs that own a module `io` of their own (r1395: Osum libc.io),
//! and module names are program-wide, so the two `io` collided.

use crate::prelude::is_ident_byte;

/// `import a.b` binds `b`, `import a.b as c` binds `c`.
pub(crate) fn import_aliases(b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    for line in b.split(|c| *c == b'\n') {
        let rest = trim_start(line);
        let Some(path) = rest.strip_prefix(b"import ") else {
            continue;
        };
        let mut i = 0;
        let mut last: &[u8] = &[];
        loop {
            let s = skip_blank(path, i);
            let e = ident_end(path, s);
            if e == s {
                break;
            }
            last = &path[s..e];
            i = e;
            if path.get(i) != Some(&b'.') {
                break;
            }
            i += 1;
        }
        let tail = trim_start(&path[i..]);
        if let Some(alias) = tail.strip_prefix(b"as ") {
            let alias = trim_start(alias);
            last = &alias[..ident_end(alias, 0)];
        }
        if !last.is_empty() {
            out.push(last);
        }
    }
    out
}

/// Is the identifier right before the `.` at `dot` an imported module (and
/// not itself a field of something, like `x.proc`)?
pub(crate) fn receiver_is_import(b: &[u8], dot: usize, aliases: &[&[u8]]) -> bool {
    let mut s = dot;
    while s > 0 && is_ident_byte(b[s - 1]) {
        s -= 1;
    }
    if s == dot || (s > 0 && b[s - 1] == b'.') {
        return false;
    }
    aliases.iter().any(|a| *a == &b[s..dot])
}

fn trim_start(b: &[u8]) -> &[u8] {
    &b[skip_blank(b, 0)..]
}

fn skip_blank(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    i
}

fn ident_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && is_ident_byte(b[i]) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_of_plain_and_renamed_imports() {
        let src = b"import std.rt\n  import libc.proc\nimport std.io as sio\nfn f() {}\n";
        assert_eq!(import_aliases(src), vec![&b"rt"[..], b"proc", b"sio"]);
    }

    #[test]
    fn module_receivers_are_not_method_calls() {
        let src = b"import libc.proc\nfn f() { proc.split(a) x.proc.split(b) s.split(c) }";
        let aliases = import_aliases(src);
        // Position of the dot right before `split` in the first match of `pat`.
        let dot = |pat: &str| src.windows(pat.len()).position(|w| w == pat.as_bytes()).unwrap() + pat.rfind(".split").unwrap();
        assert!(receiver_is_import(src, dot(" proc.split(a"), &aliases));
        assert!(!receiver_is_import(src, dot("x.proc.split(b"), &aliases));
        assert!(!receiver_is_import(src, dot("s.split(c"), &aliases));
    }
}
