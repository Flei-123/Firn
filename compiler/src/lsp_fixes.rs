// SPDX-License-Identifier: MPL-2.0
//! `textDocument/codeAction`: the `help:` suggestions of a diagnostic as edits.

use crate::lsp::{obj, text, Json};

/// One text change: replace the range (0-based line/character) by `new_text`.
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub start: (i64, i64),
    pub end: (i64, i64),
    pub new_text: String,
}

struct Fix {
    title: String,
    edit: Edit,
}

/// One suggestion form: reads the message, answers the edit for `at`.
type Rule = fn(src: &str, message: &str, at: (i64, i64), end: (i64, i64)) -> Option<Fix>;

/// The suggestion forms that can be applied without guessing.
const RULES: [Rule; 3] = [rename_to_suggestion, add_import, discard_result];

fn quoted_after<'a>(message: &'a str, lead: &str) -> Option<&'a str> {
    let rest = &message[message.find(lead)? + lead.len()..];
    rest.split_once('\'').map(|(name, _)| name)
}

fn rename_to_suggestion(_: &str, message: &str, at: (i64, i64), end: (i64, i64)) -> Option<Fix> {
    let name = quoted_after(message, "did you mean '")?;
    Some(Fix { title: format!("Change to '{name}'"), edit: Edit { start: at, end, new_text: name.to_string() } })
}

fn add_import(src: &str, message: &str, _: (i64, i64), _: (i64, i64)) -> Option<Fix> {
    let module = quoted_after(message, "add 'import ")?;
    // Behind the last import, else at the top, after a leading comment block.
    let lines: Vec<&str> = src.lines().collect();
    let after_import = lines.iter().rposition(|l| l.starts_with("import ")).map(|i| i + 1);
    let row = after_import
        .unwrap_or_else(|| lines.iter().take_while(|l| l.starts_with("//") || l.starts_with("profile ")).count());
    let at = (row as i64, 0);
    let title = format!("Add 'import {module}'");
    Some(Fix { title, edit: Edit { start: at, end: at, new_text: format!("import {module}\n") } })
}

fn discard_result(_: &str, message: &str, at: (i64, i64), _: (i64, i64)) -> Option<Fix> {
    message.contains("use `let _ = ...`").then(|| Fix {
        title: "Discard the result with 'let _ ='".to_string(),
        edit: Edit { start: at, end: at, new_text: "let _ = ".to_string() },
    })
}

fn position(at: (i64, i64)) -> Json {
    obj(vec![("line", Json::Num(at.0 as f64)), ("character", Json::Num(at.1 as f64))])
}

fn point(diagnostic: &Json, side: &str) -> Option<(i64, i64)> {
    let p = diagnostic.path(&["range", side])?;
    Some((p.get("line")?.number(), p.get("character")?.number()))
}

fn action(uri: &str, diagnostic: &Json, fix: Fix) -> Json {
    let range = obj(vec![("start", position(fix.edit.start)), ("end", position(fix.edit.end))]);
    let edit = obj(vec![("range", range), ("newText", text(&fix.edit.new_text))]);
    obj(vec![
        ("title", text(&fix.title)),
        ("kind", text("quickfix")),
        ("diagnostics", Json::Arr(vec![diagnostic.clone()])),
        ("edit", obj(vec![("changes", Json::Obj(vec![(uri.to_string(), Json::Arr(vec![edit]))]))])),
    ])
}

/// The actions for the diagnostics the editor sends along with the request.
pub fn code_actions(uri: &str, src: &str, diagnostics: &[Json]) -> Json {
    let mut out = Vec::new();
    for d in diagnostics {
        let message = d.get("message").map(|m| m.text()).unwrap_or_default();
        let (Some(start), Some(end)) = (point(d, "start"), point(d, "end")) else {
            continue;
        };
        for rule in RULES {
            if let Some(fix) = rule(src, message, start, end) {
                out.push(action(uri, d, fix));
            }
        }
    }
    Json::Arr(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(rule: Rule, src: &str, message: &str) -> Edit {
        rule(src, message, (3, 4), (3, 8)).unwrap().edit
    }

    #[test]
    fn suggested_name_replaces_the_marked_text() {
        let edit = apply(rename_to_suggestion, "", "unknown name 'cont'\nhelp: did you mean 'count'?");
        assert_eq!((edit.start, edit.end, edit.new_text.as_str()), ((3, 4), (3, 8), "count"));
    }

    #[test]
    fn import_goes_behind_the_last_import() {
        let src = "// c\nimport std.io\n\nfn main() {}\n";
        let edit = apply(add_import, src, "help: add 'import std.str' at the top of the file");
        assert_eq!((edit.start, edit.new_text.as_str()), ((2, 0), "import std.str\n"));
        let top = apply(add_import, "// c\nfn main() {}\n", "help: add 'import std.str' at the top of the file");
        assert_eq!(top.start, (1, 0));
    }

    #[test]
    fn other_messages_have_no_action() {
        assert!(RULES.iter().all(|rule| rule("", "expected type i32", (0, 0), (0, 1)).is_none()));
    }
}
