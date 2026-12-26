// SPDX-License-Identifier: MPL-2.0
//! Source positions for compiler-generated text (r1395b).
//!
//! The prelude appends wrapper functions (`fn print(..)`) after the user's
//! last line. An error inside one used to name a line the file does not
//! have (`8:20` in a 6-line file). Such tokens are moved onto the first use
//! of a wrapper in the user's text, the line that made the compiler
//! generate them.

use crate::lexer::{TokKind, Token};
use crate::prelude::{is_ident_byte, WRAPPER_CALLS};

/// Moves tokens that lie behind the end of `user_src` onto the call that
/// caused them.
pub(crate) fn remap(tokens: &mut [Token], user_src: &str) {
    let user_lines = user_src.lines().count() as u32;
    let generated = |t: &Token| t.kind != TokKind::Eof && t.span.line > user_lines;
    if !tokens.iter().any(generated) {
        return;
    }
    let (line, col, len) = first_wrapper_call(user_src).unwrap_or((user_lines.max(1), 1, 1));
    for t in tokens.iter_mut().filter(|t| generated(t)) {
        t.span.line = line;
        t.span.col = col;
        t.span.len = len;
    }
}

/// (line, column, length) of the first `name(` of a wrapper, 1-based.
fn first_wrapper_call(src: &str) -> Option<(u32, u32, u32)> {
    for (idx, text) in src.lines().enumerate() {
        let b = text.as_bytes();
        for name in WRAPPER_CALLS {
            let mut from = 0;
            while let Some(at) = text[from..].find(name) {
                let start = from + at;
                let end = start + name.len();
                let word_start = start == 0 || !(is_ident_byte(b[start - 1]) || b[start - 1] == b'.');
                if word_start && b.get(end) == Some(&b'(') {
                    return Some((idx as u32 + 1, start as u32 + 1, name.len() as u32));
                }
                from = end;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Span;

    fn tok(line: u32) -> Token {
        Token { kind: TokKind::Semi, span: Span::new(line, 20, 3), char_literal: false }
    }

    #[test]
    fn generated_tokens_land_on_the_wrapper_call() {
        let src = "fn main() {\n    print(\"x\")\n}\n";
        let mut toks = vec![tok(2), tok(5), tok(6)];
        remap(&mut toks, src);
        assert_eq!((toks[0].span.line, toks[0].span.col), (2, 20));
        assert_eq!((toks[1].span.line, toks[1].span.col, toks[1].span.len), (2, 5, 5));
        assert_eq!(toks[2].span.line, 2);
    }

    #[test]
    fn method_named_like_a_wrapper_is_not_the_call() {
        let src = "fn main() {\n    x.print(1)\n    println(2)\n}\n";
        assert_eq!(first_wrapper_call(src), Some((3, 5, 7)));
    }
}
