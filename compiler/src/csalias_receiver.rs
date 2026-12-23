// SPDX-License-Identifier: MPL-2.0
//! C# statics that are methods of their first argument: a `.name` target in
//! `tools/csalias/statics.txt` turns `Math.Max(a, b)` into `(a).max(b)` and
//! `Math.Abs(x)` into `(x).abs()`, so one spelling serves every number type.
use crate::prelude::{next_non_space, skip_block, skip_line, skip_quoted};

/// The comma or closing parenthesis that ends the first argument of the call
/// whose `(` is the next non-blank byte at or after `from`; `None` for `()`.
pub(crate) fn first_argument_end(b: &[u8], from: usize) -> Option<usize> {
    let open = from + b[from..].iter().position(|&c| c == b'(')?;
    if next_non_space(b, open + 1) == Some(b')') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open + 1;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_quoted(b, i, b[i]);
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = skip_line(b, i);
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = skip_block(b, i + 2);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b',' if depth == 0 => return Some(i),
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    None
}

/// What replaces the separator found by `first_argument_end`.
pub(crate) fn tail_text(separator: u8, method: &str) -> String {
    let close = if separator == b',' { "" } else { ")" };
    format!("){method}({close}")
}
