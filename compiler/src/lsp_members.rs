// SPDX-License-Identifier: MPL-2.0
//! What can stand behind `value.`: the fields and methods of its type.

use crate::lsp_modules::module_file;
use crate::lsp_outline::{outline, Decl, DeclKind};

const NUMBERS: [&str; 12] = ["i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64"];

/// Interface markers of the method modules; nobody calls them by hand.
const MARKERS: [&str; 2] = ["is_elem", "is_summable"];

pub struct MemberItem {
    pub name: String,
    pub is_field: bool,
    pub signature: String,
}

pub fn is_number(ty: &str) -> bool {
    NUMBERS.contains(&ty)
}

fn std_outline(doc_path: &str, module: &str) -> Vec<Decl> {
    let file = module_file(doc_path, &["std".to_string(), module.to_string()]);
    file.and_then(|f| std::fs::read_to_string(f).ok()).map(|s| outline(&s)).unwrap_or_default()
}

/// The `impl` blocks of std that give a built-in type its methods, as
/// (module, block name). `str` methods live on a stand-in struct.
fn builtin_blocks(ty: &str) -> Vec<(&'static str, &str)> {
    match ty {
        "Vec" => vec![("vec", "Vec"), ("vecmethods", "Vec")],
        "str" => vec![("strmethods", "StrMethods")],
        "u32" => vec![("nummethods", "u32")],
        "char" => vec![("chars", "char"), ("tostr", "char")],
        "Span" => vec![("core", "Span")],
        t if is_number(t) => vec![("nummethods", t)],
        _ => Vec::new(),
    }
}

/// `str` is a compiler type: its two fields are declared in no source file.
fn builtin_fields(ty: &str) -> Vec<MemberItem> {
    let fields: &[(&str, &str)] = if ty == "str" { &[("len", "len: usize"), ("ptr", "ptr: *u8")] } else { &[] };
    fields.iter().map(|(name, signature)| MemberItem { name: name.to_string(), is_field: true, signature: signature.to_string() }).collect()
}

fn method(decl: &Decl) -> MemberItem {
    MemberItem { name: decl.name.clone(), is_field: false, signature: decl.signature.clone() }
}

/// Fields and `impl` methods of `ty` among `decls`.
fn declared(decls: &[Decl], ty: &str, out: &mut Vec<MemberItem>) {
    for d in decls.iter().filter(|d| d.name == ty) {
        match d.kind {
            DeclKind::Struct => out.extend(
                d.children.iter().map(|c| MemberItem { name: c.name.clone(), is_field: true, signature: c.signature.clone() }),
            ),
            DeclKind::Impl => out.extend(d.children.iter().filter(|c| takes_self(&c.signature)).map(method)),
            _ => {}
        }
    }
}

/// `fn new()` in an `impl` is called on the type, not on a value.
fn takes_self(signature: &str) -> bool {
    parameters(signature).first().is_some_and(|p| p.trim_start_matches(['*', '&']).trim_start_matches("mut ").starts_with("self"))
}

/// The parameters of a header, split at the top-level commas.
pub fn parameters(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else {
        return Vec::new();
    };
    let (mut depth, mut current, mut out) = (0i32, String::new(), Vec::new());
    for c in signature[open + 1..].chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            ')' => break,
            ',' if depth == 0 => {
                out.push(current.trim().to_string());
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// The header of a method as the caller sees it: without the receiver.
pub fn without_receiver(signature: &str) -> String {
    let all = parameters(signature);
    let (Some(open), Some(first)) = (signature.find('('), all.first()) else {
        return signature.to_string();
    };
    let after = signature[open + 1..].find(first.as_str()).map(|k| open + 1 + k + first.len());
    let Some(after) = after else {
        return signature.to_string();
    };
    let rest = signature[after..].trim_start().trim_start_matches(',').trim_start();
    format!("{}{}", &signature[..=open], rest)
}

/// Members of a value of type `ty`, seen from the file `src` at `doc_path`.
/// `modules` are the files the document imports.
pub fn members(doc_path: &str, src: &str, modules: &[std::path::PathBuf], ty: &str) -> Vec<MemberItem> {
    let mut out = Vec::new();
    declared(&outline(src), ty, &mut out);
    for file in modules {
        if let Ok(text) = std::fs::read_to_string(file) {
            declared(&outline(&text), ty, &mut out);
        }
    }
    for (module, block) in builtin_blocks(ty) {
        // Only the methods: `StrMethods` itself is a struct whose fields `str` does not have.
        let impls: Vec<Decl> = std_outline(doc_path, module).into_iter().filter(|d| d.kind == DeclKind::Impl).collect();
        declared(&impls, block, &mut out);
    }
    out.extend(builtin_fields(ty));
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|m| !MARKERS.contains(&m.name.as_str()) && seen.insert(m.name.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receiver_is_dropped_from_a_method_header() {
        assert_eq!(without_receiver("fn push(*mut self, value: T) -> bool"), "fn push(value: T) -> bool");
        assert_eq!(without_receiver("fn len(*self) -> usize"), "fn len() -> usize");
        assert_eq!(parameters("fn f(a: fn(i32, i32) -> i32, b: Map[str, u8])").len(), 2);
    }

    #[test]
    fn constructors_are_not_value_methods() {
        assert!(takes_self("fn len(*self) -> usize"));
        assert!(!takes_self("fn new() -> Vec[T]"));
    }
}
