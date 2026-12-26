// SPDX-License-Identifier: MPL-2.0
//! `--diag=json`: one object per line and diagnostic on standard error.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::diag::{Diag, Span};
use crate::diag_edits::{suggest, Edit};
use crate::lsp::{obj, text, Json};

static ON: AtomicBool = AtomicBool::new(false);

/// The value of `--diag=`.
pub fn set_format(value: &str) -> Result<(), String> {
    match value {
        "json" => ON.store(true, Ordering::Relaxed),
        "text" => ON.store(false, Ordering::Relaxed),
        other => return Err(format!("unknown diagnostic format '{other}' (text, json)")),
    }
    Ok(())
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn number(n: u32) -> Json {
    Json::Num(f64::from(n))
}

fn head(severity: &str, code: &str, message: &str) -> Vec<(&'static str, Json)> {
    vec![("code", text(code)), ("severity", text(severity)), ("message", text(message))]
}

fn place(file: &str, line: u32, col: u32, len: u32) -> Vec<(&'static str, Json)> {
    vec![("file", text(file)), ("line", number(line)), ("col", number(col)), ("len", number(len))]
}

fn edit_of(file: &str, e: &Edit) -> Json {
    let mut fields = place(file, e.line, e.col, e.len);
    fields.push(("text", text(&e.text)));
    fields.push(("safe", Json::Bool(e.safe)));
    obj(fields)
}

/// The line of one source diagnostic; `lines` are those of its file.
pub fn diagnostic(severity: &str, d: &Diag, file: &str, lines: &[String]) -> String {
    let mut fields = head(severity, crate::codes::code_of(&d.msg), &d.msg);
    fields.push(("file", text(file)));
    let mut spans = Vec::new();
    if !d.span.is_none() {
        let Span { line, col, len, .. } = d.span;
        let mut span = place(file, line, col, len);
        span.push(("label", text(&d.label)));
        spans.push(obj(span));
    }
    fields.push(("spans", Json::Arr(spans)));
    for (key, value) in [("note", &d.note), ("help", &d.help)] {
        if let Some(v) = value {
            fields.push((key, text(v)));
        }
    }
    let edits = suggest(d, lines).iter().map(|e| edit_of(file, e)).collect();
    fields.push(("edits", Json::Arr(edits)));
    obj(fields).to_text() + "\n"
}

/// A message without a source position: driver failures.
pub fn plain(severity: &str, code: &str, message: &str, note: &str) -> String {
    let mut fields = head(severity, code, message);
    fields.push(("spans", Json::Arr(Vec::new())));
    if !note.is_empty() {
        fields.push(("note", text(note)));
    }
    fields.push(("edits", Json::Arr(Vec::new())));
    obj(fields).to_text() + "\n"
}
