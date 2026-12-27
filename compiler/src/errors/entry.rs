// SPDX-License-Identifier: MPL-2.0
//! `fn main() -> E!()` and `-> E!i32`: the declared function is renamed and a
//! plain `main` around it prints the error and exits with 1. A source step of
//! the prelude, because it needs `std.io`.

use crate::prelude::{is_ident_byte, skip_block, skip_line, skip_quoted};

const RENAMED: &str = "__error_main";

/// What `rename` made of a source file with such a `main`.
pub(crate) struct Entry {
    pub(crate) source: String,
    pub(crate) wrapper: String,
}

struct Signature<'a> {
    name_at: usize,
    params: &'a str,
    returns_code: bool,
}

pub(crate) fn rename(src: &str) -> Option<Entry> {
    let sig = find_main(src)?;
    let mut source = String::with_capacity(src.len() + RENAMED.len());
    source.push_str(&src[..sig.name_at]);
    source.push_str(RENAMED);
    source.push_str(&src[sig.name_at + "main".len()..]);
    Some(Entry { source, wrapper: wrapper(&sig) })
}

fn wrapper(sig: &Signature) -> String {
    let (params, arg) = match sig.params.split_once(':') {
        Some((_, ty)) => (format!("__start: {}", ty.trim()), "__start"),
        None => (String::new(), ""),
    };
    let call = format!(
        "{RENAMED}({arg}) catch |__e| {{ __std_io.fmt_eprint(f\"error: {{__e}}\\n\"); return 1 }}"
    );
    let body = match sig.returns_code {
        true => format!("return {call}"),
        // Generated code shares one line: statements are separated by `;`.
        false => format!("{call}; return 0"),
    };
    format!("fn main({params}) -> i32 {{ {body} }}")
}

/// The next byte that is not white space, from `i` on.
fn skip_space(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn word_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && is_ident_byte(b[i]) {
        i += 1;
    }
    i
}

fn find_main(src: &str) -> Option<Signature<'_>> {
    // Every module passes here; walking all its bytes only pays when some
    // `main` could have such a signature (comments may still be among them).
    if !src.match_indices("main").any(|(at, _)| signature(src, at).is_some()) {
        return None;
    }
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => i = skip_line(b, i),
            b'/' if b.get(i + 1) == Some(&b'*') => i = skip_block(b, i + 2),
            b'"' | b'\'' => i = skip_quoted(b, i, b[i]),
            c if is_ident_byte(c) => {
                let end = word_end(b, i);
                if &src[i..end] == "fn" {
                    if let Some(sig) = signature(src, skip_space(b, end)) {
                        return Some(sig);
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    None
}

/// `main(..) -> Set!()` or `-> Set!i32`, starting at the name.
fn signature(src: &str, name_at: usize) -> Option<Signature<'_>> {
    let b = src.as_bytes();
    let name_end = word_end(b, name_at);
    if &src[name_at..name_end] != "main" {
        return None;
    }
    let open = skip_space(b, name_end);
    if b.get(open) != Some(&b'(') {
        return None;
    }
    let close = open + src[open..].find(')')?;
    let arrow = skip_space(b, close + 1);
    if !src[arrow..].starts_with("->") {
        return None;
    }
    let set = skip_space(b, arrow + 2);
    let bang = word_end(b, set);
    if bang == set || b.get(bang) != Some(&b'!') {
        return None;
    }
    let value = src[skip_space(b, bang + 1)..].split('{').next()?.trim();
    let returns_code = match value {
        "()" => false,
        "i32" => true,
        _ => return None,
    };
    Some(Signature { name_at, params: &src[open + 1..close], returns_code })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_an_error_main() {
        let e = rename("// fn main() -> E!()\nfn main() -> E!() { }").unwrap();
        assert!(e.source.contains("fn __error_main() -> E!()"));
        assert!(e.wrapper.starts_with("fn main() -> i32 {"));
    }

    #[test]
    fn leaves_other_mains_alone() {
        assert!(rename("fn main() -> i32 { return 0 }").is_none());
        assert!(rename("fn main() { }\nfn f() -> E!i32 { return 1 }").is_none());
    }
}
