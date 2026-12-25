// SPDX-License-Identifier: MPL-2.0
//! `textDocument/codeAction`: the edits the compiler attached to a diagnostic
//! (`data.edits`, see diag_edits.rs) as quick fixes.

use crate::lsp::{obj, text, Json};

fn position(line: i64, col: i64) -> Json {
    obj(vec![("line", Json::Num(line as f64)), ("character", Json::Num(col as f64))])
}

/// One compiler edit (1-based) as an LSP text change.
fn change(edit: &Json) -> Option<(String, Json)> {
    let number = |key: &str| edit.get(key).map(|v| v.number());
    let (line, col, len) = (number("line")? - 1, number("col")? - 1, number("len")?);
    let new_text = edit.get("text")?.text().to_string();
    let range = obj(vec![("start", position(line, col)), ("end", position(line, col + len))]);
    let title = match (len, new_text.trim()) {
        (0, added) => format!("Insert '{added}'"),
        (_, new) => format!("Change to '{new}'"),
    };
    Some((title, obj(vec![("range", range), ("newText", text(&new_text))])))
}

fn action(uri: &str, diagnostic: &Json, title: &str, change: Json) -> Json {
    let changes = Json::Obj(vec![(uri.to_string(), Json::Arr(vec![change]))]);
    obj(vec![
        ("title", text(title)),
        ("kind", text("quickfix")),
        ("diagnostics", Json::Arr(vec![diagnostic.clone()])),
        ("edit", obj(vec![("changes", changes)])),
    ])
}

/// The actions for the diagnostics the editor sends along with the request.
pub fn code_actions(uri: &str, diagnostics: &[Json]) -> Json {
    let mut out = Vec::new();
    for d in diagnostics {
        let Some(Json::Arr(edits)) = d.path(&["data", "edits"]) else {
            continue;
        };
        for (title, change) in edits.iter().filter_map(change) {
            out.push(action(uri, d, &title, change));
        }
    }
    Json::Arr(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp::parse_json;

    #[test]
    fn an_edit_becomes_a_quick_fix() {
        let d = parse_json(r#"{"data":{"edits":[{"line":4,"col":5,"len":4,"text":"count"}]}}"#).unwrap();
        let out = code_actions("file:///a.fi", &[d]).to_text();
        assert!(out.contains("Change to 'count'"), "{out}");
        assert!(out.contains(r#""line":3,"character":4"#), "{out}");
    }

    #[test]
    fn a_diagnostic_without_edits_has_no_action() {
        let d = parse_json(r#"{"message":"expected type i32"}"#).unwrap();
        assert_eq!(code_actions("file:///a.fi", &[d]).to_text(), "[]");
    }
}
