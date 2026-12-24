// SPDX-License-Identifier: MPL-2.0
//! The literals that may span lines:
//!
//! * `"""..."""` (also `b` / `u`): escapes as usual; a line break directly
//!   behind the opening quotes is not part of the text.
//! * `r"..."`, `r#"..."#` (any number of `#`): raw, no escapes; ends at a `"`
//!   followed by as many `#` as it opened with.
//!
//! Twin: `lex_long_string` in `lib/firnc1/lexlong.fi`.

use crate::strings::{decode_literal, LitError, LitKind, LitValue};

type Lexed = (LitKind, Result<LitValue, LitError>, usize);

/// Same contract as `strings::lex_string_literal`; `None` when neither form
/// starts at `pos`.
pub fn lex_long_literal(src: &[char], pos: usize) -> Option<Lexed> {
    raw(src, pos).or_else(|| triple(src, pos))
}

fn quotes(src: &[char], at: usize, n: usize) -> bool {
    (at..at + n).all(|i| src.get(i) == Some(&'"'))
}

/// The lexer resumes after the opening line, as for `"`: swallowing the rest of
/// the file would add a second error about the block that never ends.
fn unclosed(src: &[char], pos: usize, closer: &str) -> Lexed {
    let end = src[pos..].iter().position(|&c| c == '\n').map_or(src.len(), |n| pos + n);
    let msg = format!("string literal without a closing {}", closer);
    (LitKind::Str, Err(LitError { off: 0, msg }), end - pos)
}

fn raw(src: &[char], pos: usize) -> Option<Lexed> {
    if src.get(pos) != Some(&'r') {
        return None;
    }
    let hashes = src[pos + 1..].iter().take_while(|&&c| c == '#').count();
    let open = pos + 1 + hashes;
    if src.get(open) != Some(&'"') {
        return None;
    }
    let closes = |i: usize| src[i] == '"' && (1..=hashes).all(|k| src.get(i + k) == Some(&'#'));
    let Some(end) = (open + 1..src.len()).find(|&i| closes(i)) else {
        return Some(unclosed(src, pos, &format!("\"{}", "#".repeat(hashes))));
    };
    // the decoder sees every backslash doubled, so none of them escapes
    let mut body = Vec::new();
    for &c in normalized(&src[open + 1..end]).iter() {
        body.push(c);
        if c == '\\' {
            body.push('\\');
        }
    }
    Some((LitKind::Str, decode_literal(LitKind::Str, &body), end + 1 + hashes - pos))
}

fn triple(src: &[char], pos: usize) -> Option<Lexed> {
    let (kind, open) = match src.get(pos)? {
        'b' => (LitKind::Bytes, pos + 1),
        'u' => (LitKind::Str16, pos + 1),
        _ => (LitKind::Str, pos),
    };
    if !quotes(src, open, 3) {
        return None;
    }
    let mut start = open + 3;
    let first_line = src[start..].iter().position(|&c| c != '\r').map(|n| start + n);
    if first_line.is_some_and(|i| src[i] == '\n') {
        start = first_line.map_or(start, |i| i + 1);
    }
    let mut i = start;
    while i < src.len() && !quotes(src, i, 3) {
        i += if src[i] == '\\' { 2 } else { 1 };
    }
    if i >= src.len() {
        return Some(unclosed(src, pos, "\"\"\""));
    }
    // further quotes directly before the closer belong to the text
    while src.get(i + 3) == Some(&'"') {
        i += 1;
    }
    let lead = (start - pos) as u32;
    let res = decode_literal(kind, &normalized(&src[start..i])).map_err(|e| LitError { off: e.off + lead, ..e });
    Some((kind, res, i + 3 - pos))
}

/// For the source passes that run before the lexer: behind the raw or triple
/// quoted literal whose first `"` is at `i`, `None` for any other literal.
pub(crate) fn skip_long(b: &[u8], i: usize) -> Option<usize> {
    let hashes = b[..i].iter().rev().take_while(|&&c| c == b'#').count();
    let r = (i - hashes).checked_sub(1).filter(|&r| b[r] == b'r');
    if r.is_some_and(|r| r == 0 || !crate::prelude::is_ident_byte(b[r - 1])) {
        let closes = |k: usize| b[k] == b'"' && (1..=hashes).all(|h| b.get(k + h) == Some(&b'#'));
        return Some((i + 1..b.len()).find(|&k| closes(k)).map_or(b.len(), |k| k + 1 + hashes));
    }
    if !b[i..].starts_with(b"\"\"\"") {
        return None;
    }
    let mut k = i + 3;
    while k < b.len() && !b[k..].starts_with(b"\"\"\"") {
        k += if b[k] == b'\\' { 2 } else { 1 };
    }
    while b.get(k + 3) == Some(&b'"') {
        k += 1;
    }
    Some((k + 3).min(b.len()))
}

/// Line ends of the source file are `\n` in the text.
fn normalized(body: &[char]) -> Vec<char> {
    let crlf = |i: usize| body[i] == '\r' && body.get(i + 1) == Some(&'\n');
    (0..body.len()).filter(|&i| !crlf(i)).map(|i| body[i]).collect()
}
