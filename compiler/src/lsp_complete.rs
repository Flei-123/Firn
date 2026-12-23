// SPDX-License-Identifier: MPL-2.0
//! `textDocument/completion` after a dot and `textDocument/signatureHelp`.

use std::path::PathBuf;

use crate::lsp::{num, obj, text, Analysis, Json};
use crate::lsp_cursor::{open_call, receiver_chain};
use crate::lsp_infer::Context;
use crate::lsp_members::{parameters, without_receiver};
use crate::lsp_modules::{imported_path, module_file};
use crate::lsp_outline::{outline, DeclKind};

// LSP CompletionItemKind.
const METHOD: i64 = 2;
const FIELD: i64 = 5;

/// The files and names the document imports.
fn imports(doc_path: &str, a: &Analysis) -> (Vec<PathBuf>, Vec<String>) {
    let aliases: Vec<String> = a.symbols.iter().filter(|s| s.kind == "module").map(|s| s.name.clone()).collect();
    let files = aliases
        .iter()
        .filter_map(|alias| module_file(doc_path, &imported_path(&a.symbols, alias)?))
        .collect();
    (files, aliases)
}

/// Fields and methods of the value before the dot; `None` when its type is unknown.
pub fn value_members(doc_path: &str, src: &str, a: &Analysis, line0: u32, char0: u32) -> Option<Vec<Json>> {
    let chain = receiver_chain(src.lines().nth(line0 as usize)?, char0 as usize)?;
    let (files, aliases) = imports(doc_path, a);
    let context = Context::new(doc_path, src, &files, &aliases, line0);
    let ty = context.type_of_chain(&chain)?;
    let items: Vec<Json> = context
        .members(&ty)
        .iter()
        .map(|m| {
            let detail = if m.is_field { m.signature.clone() } else { without_receiver(&m.signature) };
            obj(vec![
                ("label", text(&m.name)),
                ("kind", num(if m.is_field { FIELD } else { METHOD })),
                ("detail", text(&detail)),
            ])
        })
        .collect();
    (!items.is_empty()).then_some(items)
}

/// The header of the function that `callee` names at the cursor.
fn header_of(doc_path: &str, src: &str, a: &Analysis, line0: u32, callee: &str) -> Option<String> {
    let (files, aliases) = imports(doc_path, a);
    let function_in = |source: &str, name: &str| {
        outline(source).into_iter().find(|d| d.kind == DeclKind::Function && d.name == name).map(|d| d.signature)
    };
    let Some((receiver, name)) = callee.rsplit_once('.') else {
        return function_in(src, callee);
    };
    if let Some(path) = imported_path(&a.symbols, receiver) {
        let file = module_file(doc_path, &path)?;
        return function_in(&std::fs::read_to_string(file).ok()?, name);
    }
    let context = Context::new(doc_path, src, &files, &aliases, line0);
    let chain: Vec<String> = receiver.split('.').map(str::to_string).collect();
    let ty = context.type_of_chain(&chain)?;
    let member = context.members(&ty).into_iter().find(|m| !m.is_field && m.name == name)?;
    Some(without_receiver(&member.signature))
}

pub fn signature_help(doc_path: &str, src: &str, a: &Analysis, line0: u32, char0: u32) -> Json {
    let Some(call) = open_call(src, line0, char0) else {
        return Json::Null;
    };
    let Some(header) = header_of(doc_path, src, a, line0, &call.callee) else {
        return Json::Null;
    };
    let list: Vec<Json> = parameters(&header).iter().map(|p| obj(vec![("label", text(p))])).collect();
    let signature = obj(vec![("label", text(&header)), ("parameters", Json::Arr(list))]);
    obj(vec![
        ("signatures", Json::Arr(vec![signature])),
        ("activeSignature", num(0)),
        ("activeParameter", num(call.argument as i64)),
    ])
}
