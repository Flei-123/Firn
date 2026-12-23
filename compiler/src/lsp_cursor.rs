// SPDX-License-Identifier: MPL-2.0
//! Reading the text left of the cursor: the receiver of a `.` and the open call.

/// How far back a call may start.
const CALL_LINES: usize = 20;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The names left of `.partial` at `char0`: `a.b.pu` -> `["a", "b"]`.
/// A text literal as receiver is answered as `"`.
pub fn receiver_chain(line: &str, char0: usize) -> Option<Vec<String>> {
    let chars: Vec<char> = line.chars().take(char0).collect();
    let mut i = chars.len();
    while i > 0 && is_word(chars[i - 1]) {
        i -= 1;
    }
    let mut chain = Vec::new();
    while i > 0 && chars[i - 1] == '.' {
        i -= 1;
        if i > 0 && chars[i - 1] == '"' {
            chain.push("\"".to_string());
            break;
        }
        let end = i;
        while i > 0 && is_word(chars[i - 1]) {
            i -= 1;
        }
        if i == end {
            return None;
        }
        chain.push(chars[i..end].iter().collect());
    }
    chain.reverse();
    (!chain.is_empty()).then_some(chain)
}

pub struct Call {
    /// `f`, `io.print` or `v.push`, as written.
    pub callee: String,
    /// Which argument the cursor is in, from 0.
    pub argument: usize,
}

/// The innermost call whose `(` is still open at the cursor.
pub fn open_call(src: &str, line0: u32, char0: u32) -> Option<Call> {
    let first = (line0 as usize).saturating_sub(CALL_LINES);
    let mut text = String::new();
    for (i, line) in src.lines().enumerate().skip(first).take(line0 as usize - first + 1) {
        let code: String = if i == line0 as usize { line.chars().take(char0 as usize).collect() } else { line.to_string() };
        text.push_str(&blank_strings_and_comments(&code));
        text.push('\n');
    }
    let chars: Vec<char> = text.trim_end_matches('\n').chars().collect();
    let (mut depth, mut argument) = (0i32, 0usize);
    for i in (0..chars.len()).rev() {
        match chars[i] {
            ')' | ']' | '}' => depth += 1,
            '(' if depth == 0 => return callee_before(&chars[..i]).map(|callee| Call { callee, argument }),
            '{' | '[' if depth == 0 => argument = 0,
            '(' | '[' | '{' => depth -= 1,
            ',' if depth == 0 => argument += 1,
            _ => {}
        }
    }
    None
}

fn callee_before(chars: &[char]) -> Option<String> {
    let mut end = chars.len();
    // `vec_new[str](`: the type arguments are not part of the name.
    if end > 0 && chars[end - 1] == ']' {
        end = chars[..end].iter().rposition(|c| *c == '[')?;
    }
    let mut start = end;
    while start > 0 && (is_word(chars[start - 1]) || chars[start - 1] == '.') {
        start -= 1;
    }
    let name: String = chars[start..end].iter().collect();
    let keyword = matches!(name.as_str(), "if" | "while" | "for" | "match" | "return" | "fn");
    let declaration = chars[..start].iter().collect::<String>().trim_end().ends_with("fn");
    (!name.is_empty() && !keyword && !declaration).then_some(name)
}

/// Same length, with the inside of literals and comments blanked: their
/// parentheses and commas are not code.
fn blank_strings_and_comments(line: &str) -> String {
    let mut out = String::new();
    let (mut quote, mut escaped, mut last) = (None, false, ' ');
    for c in line.chars() {
        match quote {
            Some(q) => {
                let closing = c == q && !escaped;
                escaped = c == '\\' && !escaped;
                if closing {
                    quote = None;
                }
                out.push(if closing { c } else { ' ' });
            }
            None if c == '/' && last == '/' => {
                out.pop();
                break;
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
        last = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_before_the_dot() {
        assert_eq!(receiver_chain("    v.", 6), Some(vec!["v".to_string()]));
        assert_eq!(receiver_chain("    a.b.pu", 10), Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(receiver_chain("    \"x\".", 8), Some(vec!["\"".to_string()]));
        assert_eq!(receiver_chain("    pri", 7), None);
        assert_eq!(receiver_chain("    f().", 8), None);
    }

    #[test]
    fn the_open_call_and_its_argument() {
        let call = open_call("fn main() {\n    add(1, len(\"a,)\"), \n", 1, 23).unwrap();
        assert_eq!((call.callee.as_str(), call.argument), ("add", 2));
        let generic = open_call("x = vec_new[str](", 0, 17).unwrap();
        assert_eq!(generic.callee, "vec_new");
        assert!(open_call("if (a", 0, 5).is_none());
        assert!(open_call("fn f(a", 0, 6).is_none());
    }
}
