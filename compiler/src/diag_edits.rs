// SPDX-License-Identifier: MPL-2.0
//! The source edits a diagnostic suggests: the data behind `--diag=json`,
//! `firn fix` and the quick fixes of the language server.

use crate::diag::{distance, tolerance, Diag};

/// Replace `len` characters at `line`:`col` (both 1-based) by `text`.
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub line: u32,
    pub col: u32,
    pub len: u32,
    pub text: String,
    /// `true`: can be applied without reading it (`firn fix` does).
    pub safe: bool,
}

struct Site<'a> {
    diag: &'a Diag,
    /// Message, note and help in one, the suggestions live in all three.
    words: String,
    lines: &'a [String],
}

impl Site<'_> {
    fn line(&self) -> Vec<char> {
        let at = self.diag.span.line.saturating_sub(1) as usize;
        self.lines.get(at).map(|l| l.chars().collect()).unwrap_or_default()
    }

    fn start(&self) -> usize {
        self.diag.span.col.saturating_sub(1) as usize
    }

    fn edit(&self, at: usize, len: usize, text: &str, safe: bool) -> Edit {
        Edit { line: self.diag.span.line, col: at as u32 + 1, len: len as u32, text: text.to_string(), safe }
    }
}

type Rule = fn(&Site) -> Option<Edit>;

/// One entry per suggestion form.
const RULES: [Rule; 8] =
    [rename, add_import, discard_result, plain_punctuation, let_to_var, pass_inout, convert, widen_needs];

pub fn suggest(diag: &Diag, lines: &[String]) -> Vec<Edit> {
    let mut words = diag.msg.clone();
    for extra in [&diag.note, &diag.help].into_iter().flatten() {
        words.push('\n');
        words.push_str(extra);
    }
    let site = Site { diag, words, lines };
    RULES.iter().filter_map(|rule| rule(&site)).collect()
}

fn quoted_after<'a>(words: &'a str, lead: &str) -> Option<&'a str> {
    let rest = &words[words.find(lead)? + lead.len()..];
    rest.split_once('\'').map(|(name, _)| name)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// (start, word) of every identifier in `line`.
fn words_of(line: &[char]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() {
        let start = i;
        while i < line.len() && is_word(line[i]) {
            i += 1;
        }
        if i > start {
            out.push((start, line[start..i].iter().collect()));
        } else {
            i += 1;
        }
    }
    out
}

/// The marker may sit on the receiver or the whole call, so the misspelled
/// word is the first similar one from there on.
fn rename(site: &Site) -> Option<Edit> {
    let name = quoted_after(&site.words, "did you mean '")?;
    let near = |word: &str| word != name && distance(word, name) <= tolerance(word);
    let words = words_of(&site.line());
    let from = site.start();
    let after = words.iter().find(|(at, w)| *at >= from && near(w));
    let (at, old) = after.or_else(|| words.iter().find(|(_, w)| near(w)))?;
    Some(site.edit(*at, old.chars().count(), name, true))
}

/// Behind the last import, else behind a leading comment and profile block.
fn add_import(site: &Site) -> Option<Edit> {
    let module = quoted_after(&site.words, "add 'import ")?;
    let last = site.lines.iter().rposition(|l| l.starts_with("import ")).map(|i| i + 1);
    let row = last.unwrap_or_else(|| {
        site.lines.iter().take_while(|l| l.starts_with("//") || l.starts_with("profile ")).count()
    });
    Some(Edit { line: row as u32 + 1, col: 1, len: 0, text: format!("import {module}\n"), safe: true })
}

fn discard_result(site: &Site) -> Option<Edit> {
    if !site.words.contains("use `let _ = ...`") {
        return None;
    }
    let statement_start = site.line().iter().take(site.start()).all(|c| c.is_whitespace());
    statement_start.then(|| site.edit(site.start(), 0, "let _ = ", true))
}

/// Typographic characters pasted from a document or a chat.
fn plain_punctuation(site: &Site) -> Option<Edit> {
    let found = quoted_after(&site.diag.msg, "unknown character '")?.chars().next()?;
    let plain = match found {
        '\u{201c}' | '\u{201d}' | '\u{201e}' => "\"",
        '\u{2018}' | '\u{2019}' => "'",
        '\u{2013}' | '\u{2014}' | '\u{2212}' => "-",
        '\u{a0}' => " ",
        _ => return None,
    };
    Some(site.edit(site.start(), 1, plain, true))
}

/// `let x` above the assignment becomes `var x`.
/// The span of an effect message covers the clause, the help is the clause
/// that would be enough. Not `safe`: it changes what the function promises.
fn widen_needs(site: &Site) -> Option<Edit> {
    if !site.diag.msg.contains("but also touches") {
        return None;
    }
    let clause = site.diag.help.as_deref()?;
    Some(site.edit(site.start(), site.diag.span.len as usize, clause, false))
}

fn let_to_var(site: &Site) -> Option<Edit> {
    let msg = &site.diag.msg;
    let name = if msg.contains("changes its receiver") {
        quoted_after(msg, "but '")?
    } else if msg.contains("is bound with 'let' and cannot be modified") {
        quoted_after(msg, "'")?
    } else {
        return None;
    };
    let upto = (site.diag.span.line as usize).min(site.lines.len());
    for row in (0..upto).rev() {
        let line: Vec<char> = site.lines[row].chars().collect();
        let words = words_of(&line);
        if let Some(pair) = words.windows(2).find(|p| p[0].1 == "let" && p[1].1 == name) {
            let (line, col) = (row as u32 + 1, pair[0].0 as u32 + 1);
            return Some(Edit { line, col, len: 3, text: "var".to_string(), safe: true });
        }
    }
    None
}

fn pass_inout(site: &Site) -> Option<Edit> {
    let name = quoted_after(&site.diag.msg, "must be passed as 'inout ")?;
    let line = site.line();
    let (at, _) = words_of(&line).into_iter().find(|(at, w)| *at >= site.start() && w == name)?;
    let amp = usize::from(at > 0 && line[at - 1] == '&');
    Some(site.edit(at - amp, name.chars().count() + amp, &format!("inout {name}"), true))
}

/// Not safe: a narrowing conversion can panic at run time.
fn convert(site: &Site) -> Option<Edit> {
    let target = quoted_after(&site.words, "write '<value> as ")?;
    let line = site.line();
    let end = site.start() + site.diag.span.len as usize;
    let whole = line.get(site.start()..end)?.iter().all(|c| is_word(*c));
    let call = line.get(end).is_some_and(|c| matches!(c, '(' | '[' | '.'));
    (whole && !call).then(|| site.edit(end, 0, &format!(" as {target}"), false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Span;

    fn edits(source: &str, at: (u32, u32, u32), msg: &str, help: Option<&str>) -> Vec<Edit> {
        let lines: Vec<String> = source.lines().map(str::to_string).collect();
        let span = Span::new(at.0, at.1, at.2);
        let diag = Diag { msg: msg.into(), span, label: "here".into(), note: None, help: help.map(str::to_string) };
        suggest(&diag, &lines)
    }

    fn spot(e: &Edit) -> (u32, u32, u32, &str) {
        (e.line, e.col, e.len, e.text.as_str())
    }

    #[test]
    fn suggested_name_replaces_the_similar_word() {
        let found = edits("  return s.valu()", (1, 10, 1), "no method", Some("did you mean 'value'?"));
        assert_eq!(spot(&found[0]), (1, 12, 4, "value"));
    }

    #[test]
    fn import_goes_behind_the_last_import() {
        let src = "// c\nimport std.io\n\nfn main() {}";
        let found = edits(src, (4, 1, 1), "unknown name 'str'", Some("add 'import std.str' at the top of the file"));
        assert_eq!(spot(&found[0]), (3, 1, 0, "import std.str\n"));
    }

    #[test]
    fn let_becomes_var() {
        let src = "  let n: i32 = 0\n  n += 1";
        let found = edits(src, (2, 3, 1), "'n' is bound with 'let' and cannot be modified", None);
        assert_eq!(spot(&found[0]), (1, 3, 3, "var"));
    }

    #[test]
    fn inout_replaces_the_address_operator() {
        let found = edits("  f(&v)", (1, 5, 2), "argument 1 of 'f' is 'inout' and must be passed as 'inout v'", None);
        assert_eq!(spot(&found[0]), (1, 5, 2, "inout v"));
    }

    #[test]
    fn other_messages_have_no_edit() {
        assert!(edits("x", (1, 1, 1), "expected type i32, found bool", None).is_empty());
    }
}
