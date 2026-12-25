// SPDX-License-Identifier: MPL-2.0
//! Where a text literal and a hole of an f-string end. A hole takes any expression, so it may
//! hold braces, text literals and further f-strings. The lexer, the parser and the rewriters
//! that run before them all ask here.

/// One unit of source text: the lexer scans `char`, the source rewriters scan octets.
pub(crate) trait Unit: Copy {
    fn code(self) -> u32;
}

impl Unit for u8 {
    fn code(self) -> u32 {
        self.into()
    }
}

impl Unit for char {
    fn code(self) -> u32 {
        self.into()
    }
}

fn is<T: Unit>(src: &[T], at: usize, c: char) -> bool {
    src.get(at).is_some_and(|u| u.code() == u32::from(c))
}

fn is_ident<T: Unit>(src: &[T], at: usize) -> bool {
    let c = char::from_u32(src[at].code()).unwrap_or(' ');
    c == '_' || c.is_alphanumeric()
}

/// Is the quote at `quote` the start of an f-string (`f"`)?
pub(crate) fn opens_fstring<T: Unit>(src: &[T], quote: usize) -> bool {
    quote > 0 && is(src, quote - 1, 'f') && (quote < 2 || !is_ident(src, quote - 2))
}

/// The index behind the literal whose opening quote is at `quote`; `None` when it stays open.
pub(crate) fn literal_end<T: Unit>(src: &[T], quote: usize, interpolated: bool) -> Option<usize> {
    let mut i = quote + 1;
    while i < src.len() {
        if is(src, i, '\\') {
            i += 2;
        } else if is(src, i, '"') {
            return Some(i + 1);
        } else if is(src, i, '\n') {
            return None;
        } else if interpolated && is(src, i, '{') {
            i = if is(src, i + 1, '{') { i + 2 } else { hole_end(src, i)? + 1 };
        } else {
            i += 1;
        }
    }
    None
}

/// The index behind a character literal at `quote`, `quote + 1` when none starts there.
fn char_end<T: Unit>(src: &[T], quote: usize) -> usize {
    let mut i = quote + 1;
    if is(src, i, '\\') {
        i += 2;
        while i < src.len() && i < quote + 12 && !is(src, i, '\'') {
            i += 1;
        }
    } else {
        i += 1;
    }
    if is(src, i, '\'') {
        i + 1
    } else {
        quote + 1
    }
}

/// The index of the `}` that closes the hole opened by the `{` at `open`.
pub(crate) fn hole_end<T: Unit>(src: &[T], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < src.len() {
        if is(src, i, '"') {
            i = literal_end(src, i, opens_fstring(src, i))?;
            continue;
        }
        if is(src, i, '\'') {
            i = char_end(src, i);
            continue;
        }
        if is(src, i, '{') {
            depth += 1;
        } else if is(src, i, '}') {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        } else if is(src, i, '\n') {
            return None;
        }
        i += 1;
    }
    None
}

/// Does a format spec hold a field inside a field (`{x:{{w}}}`)?
pub(crate) fn nests_twice(spec: &[char]) -> bool {
    let mut depth = 0usize;
    spec.iter().any(|&c| {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_holds_braces_texts_and_fstrings() {
        for src in [r#"{if b { "}" } else { "n" }}x"#, r#"{f"{f"}"}"}x"#, "{c == '}'}x"] {
            assert_eq!(hole_end(src.as_bytes(), 0), Some(src.len() - 2), "{src}");
        }
    }

    #[test]
    fn an_open_hole_has_no_end() {
        assert_eq!(hole_end(b"{a + \"}\"", 0), None);
    }
}
