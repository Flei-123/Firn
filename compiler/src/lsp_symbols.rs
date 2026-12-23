// SPDX-License-Identifier: MPL-2.0
//! `textDocument/documentSymbol` and `workspace/symbol`.

use std::path::{Path, PathBuf};

use crate::lsp::{num, obj, path_to_uri, range, text, Json};
use crate::lsp_outline::{outline, Decl, DeclKind};

/// Bounds for a workspace search: a huge tree must not freeze the editor.
const MAX_FILES: usize = 4000;
const MAX_RESULTS: usize = 500;
const SKIPPED_DIRS: [&str; 4] = ["target", "node_modules", "vendor", "dist"];

/// LSP SymbolKind.
fn symbol_kind(kind: DeclKind) -> i64 {
    match kind {
        DeclKind::Function => 12,
        DeclKind::Method => 6,
        DeclKind::Struct => 23,
        DeclKind::Enum => 10,
        DeclKind::Field => 8,
        DeclKind::Variant => 22,
        DeclKind::Constant => 14,
        DeclKind::Static => 13,
        DeclKind::Impl => 19,
        DeclKind::Interface => 11,
    }
}

fn document_symbol(d: &Decl) -> Json {
    let name_range = || range(d.line, d.col, d.name.chars().count() as u32);
    let whole = obj(vec![
        ("start", obj(vec![("line", num(d.line.saturating_sub(1) as i64)), ("character", num(0))])),
        ("end", obj(vec![("line", num(d.end_line as i64)), ("character", num(0))])),
    ]);
    obj(vec![
        ("name", text(&d.name)),
        ("detail", text(&d.signature)),
        ("kind", num(symbol_kind(d.kind))),
        ("range", whole),
        ("selectionRange", name_range()),
        ("children", Json::Arr(d.children.iter().map(document_symbol).collect())),
    ])
}

pub fn document_symbols(src: &str) -> Json {
    Json::Arr(outline(src).iter().map(document_symbol).collect())
}

fn source_files(root: &Path) -> Vec<PathBuf> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_str()) {
                pending.push(entry.path());
            } else if kind.is_file() && name.ends_with(".fi") {
                files.push(entry.path());
            }
        }
        if files.len() >= MAX_FILES {
            break;
        }
    }
    files.sort();
    files
}

/// All letters of `query` in order, ignoring case: what editors expect.
fn matches(name: &str, query: &str) -> bool {
    let mut letters = name.chars().flat_map(char::to_lowercase);
    query.chars().flat_map(char::to_lowercase).all(|q| letters.any(|c| c == q))
}

fn collect(decls: &[Decl], container: &str, uri: &str, query: &str, out: &mut Vec<Json>) {
    for d in decls {
        if d.kind != DeclKind::Impl && matches(&d.name, query) && out.len() < MAX_RESULTS {
            let location = obj(vec![("uri", text(uri)), ("range", range(d.line, d.col, d.name.chars().count() as u32))]);
            out.push(obj(vec![
                ("name", text(&d.name)),
                ("kind", num(symbol_kind(d.kind))),
                ("location", location),
                ("containerName", text(container)),
            ]));
        }
        collect(&d.children, &d.name, uri, query, out);
    }
}

pub fn workspace_symbols(roots: &[PathBuf], query: &str) -> Json {
    let mut out = Vec::new();
    for root in roots {
        for file in source_files(root) {
            if out.len() >= MAX_RESULTS {
                break;
            }
            if let Ok(src) = std::fs::read_to_string(&file) {
                collect(&outline(&src), "", &path_to_uri(&file), query, &mut out);
            }
        }
    }
    Json::Arr(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_is_a_subsequence() {
        assert!(matches("parse_header", "phd"));
        assert!(matches("Point", "point"));
        assert!(!matches("Point", "pz"));
    }
}
