// SPDX-License-Identifier: MPL-2.0
//! `derive(Json)`, reading side: `T.from_json(text)` for a non-generic struct
//! whose fields can all be read back. firnc1 twin: `lib/firnc1/derive_readgen.fi`.

use super::decl::{Body, Decl};

const READER: &str = "derive_read";

enum Field {
    Signed(u32),
    Unsigned(u32),
    Float,
    Bool,
    Text,
    Nested,
}

/// The structs of `decls` that get a `from_json`. A struct may only nest other
/// structs of this set, so the set shrinks until it is closed.
pub fn readable<'a>(decls: &[&'a Decl]) -> Vec<&'a str> {
    let mut names: Vec<&str> =
        decls.iter().filter(|d| d.generics.is_empty() && matches!(d.body, Body::Struct(_))).map(|d| d.name.as_str()).collect();
    loop {
        let before = names.len();
        let known = names.clone();
        names.retain(|name| {
            let decl = decls.iter().find(|d| d.name == *name);
            let Some(Body::Struct(fields)) = decl.map(|d| &d.body) else { return false };
            fields.iter().all(|(_, ty)| kind(ty, &known).is_some())
        });
        if names.len() == before {
            return names;
        }
    }
}

fn kind(ty: &str, structs: &[&str]) -> Option<Field> {
    Some(match ty {
        "i8" => Field::Signed(8),
        "i16" => Field::Signed(16),
        "i32" => Field::Signed(32),
        "i64" | "isize" => Field::Signed(64),
        "u8" => Field::Unsigned(8),
        "u16" => Field::Unsigned(16),
        "u32" => Field::Unsigned(32),
        "u64" | "usize" => Field::Unsigned(64),
        "f32" | "f64" => Field::Float,
        "bool" => Field::Bool,
        "str" => Field::Text,
        _ if structs.contains(&ty) => Field::Nested,
        _ => return None,
    })
}

/// The two functions, on one line so that the lines of the file stay put.
pub fn methods(decl: &Decl, fields: &[(String, String)], structs: &[&str]) -> String {
    let name = &decl.name;
    let result = format!("{READER}.JsonReadError!{name}");
    let mut body = format!("let top: u32 = try {READER}.object(r, node); ");
    let mut inits = Vec::with_capacity(fields.len());
    for (at, (field, ty)) in fields.iter().enumerate() {
        let Some(kind) = kind(ty, structs) else { return String::new() };
        body.push_str(&read_field(at, field, ty, &kind));
        inits.push(format!("{field}: {}", converted(at, ty, &kind)));
    }
    format!(
        "fn from_json(source: str) -> {result} {{ var reader = {READER}.reader_new(); defer {READER}.reader_free(&reader); \
let root: u32 = try {READER}.parse(&reader, source); let value = try {name}.from_json_node(&reader, root); return value }} \
fn from_json_node(r: *{READER}.Reader, node: u32) -> {result} {{ {body}return {name} {{ {} }} }} ",
        inits.join(", ")
    )
}

fn read_field(at: usize, field: &str, ty: &str, kind: &Field) -> String {
    let call = match kind {
        Field::Signed(bits) => format!("{READER}.signed(r, top, \"{field}\", {bits})"),
        Field::Unsigned(bits) => format!("{READER}.unsigned(r, top, \"{field}\", {bits})"),
        Field::Float => format!("{READER}.float(r, top, \"{field}\")"),
        Field::Bool => format!("{READER}.boolean(r, top, \"{field}\")"),
        Field::Text => format!("{READER}.text(r, top, \"{field}\")"),
        Field::Nested => {
            return format!(
                "let m{at}: u32 = try {READER}.member(r, top, \"{field}\"); let v{at} = try {ty}.from_json_node(r, m{at}); "
            )
        }
    };
    format!("let v{at} = try {call}; ")
}

fn converted(at: usize, ty: &str, kind: &Field) -> String {
    // The reader hands out the widest type of each class.
    let exact = matches!(ty, "i64" | "u64" | "f64");
    match kind {
        Field::Signed(_) | Field::Unsigned(_) | Field::Float if !exact => format!("v{at} as {ty}"),
        _ => format!("v{at}"),
    }
}
