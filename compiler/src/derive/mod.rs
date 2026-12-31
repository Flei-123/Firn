// SPDX-License-Identifier: MPL-2.0
mod decl;
mod emit;
mod emit_enum;
mod expr;
mod read;

pub struct Fail {
    pub line: u32,
    pub col: u32,
    pub len: u32,
    pub msg: String,
}

const ATTR_OPEN: &str = "#[derive(";
const DERIVE_MODULE: &str = "std.derive";
const READ_MODULE: &str = "std.derive_read";
const KNOWN: &[&str] = &["Debug", "Eq", "Ord", "Hash", "Clone", "Default", "Json"];

fn position(src: &str, at: usize) -> (u32, u32) {
    let before = &src[..at];
    let line = before.matches('\n').count() as u32 + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) as u32 + 1;
    (line, col)
}

fn fail(src: &str, at: usize, len: usize, msg: String) -> Fail {
    let (line, col) = position(src, at);
    Fail { line, col, len: len as u32, msg }
}

fn parse_names(src: &str, attr: usize) -> Result<(Vec<String>, usize), Fail> {
    let start = attr + ATTR_OPEN.len();
    let Some(rel) = src[start..].find(")]") else {
        return Err(fail(src, attr, ATTR_OPEN.len(), "unterminated derive attribute, expected ')]'".to_string()));
    };
    let names: Vec<String> = src[start..start + rel].split(',').map(|s| s.trim().to_string()).collect();
    for n in &names {
        if !KNOWN.contains(&n.as_str()) {
            let msg = format!("unknown derive '{}', known: {}", n, KNOWN.join(", "));
            return Err(fail(src, attr, ATTR_OPEN.len() + rel + 2, msg));
        }
    }
    Ok((names, start + rel + 2))
}

struct Site {
    attr: usize,
    attr_end: usize,
    names: Vec<String>,
    decl: decl::Decl,
}

fn sites(src: &str) -> Result<Vec<Site>, Fail> {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let lead = line.len() - line.trim_start().len();
        if line[lead..].starts_with(ATTR_OPEN) {
            let attr = offset + lead;
            let (names, attr_end) = parse_names(src, attr)?;
            let decl = decl::parse(src, attr, attr_end)?;
            out.push(Site { attr, attr_end, names, decl });
        }
        offset += line.len();
    }
    Ok(out)
}

pub fn expand(src: &str) -> Result<Option<String>, Fail> {
    if !src.contains(ATTR_OPEN) {
        return Ok(None);
    }
    let sites = sites(src)?;
    let json: Vec<&decl::Decl> =
        sites.iter().filter(|s| s.names.iter().any(|n| n == "Json")).map(|s| &s.decl).collect();
    let readable = read::readable(&json);
    let mut blanks: Vec<(usize, usize)> = Vec::new();
    let mut inserts: Vec<(usize, String)> = Vec::new();
    for site in &sites {
        let text = emit::generate(&site.decl, &site.names, &readable)
            .map_err(|m| fail(src, site.attr, ATTR_OPEN.len(), m))?;
        blanks.push((site.attr, site.attr_end));
        inserts.push((site.decl.end, text));
    }
    let mut modules = vec![DERIVE_MODULE];
    if !readable.is_empty() {
        modules.push(READ_MODULE);
    }
    let imports: String =
        modules.iter().filter(|m| !imported(src, m)).map(|m| format!("import {m}; ")).collect();
    Ok(Some(apply(src, blanks, inserts, imports)))
}

/// `std.derive` must not count as imported because `std.derive_read` is.
fn imported(src: &str, module: &str) -> bool {
    let text = format!("import {module}");
    src.match_indices(&text)
        .any(|(at, _)| !src[at + text.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

fn apply(src: &str, blanks: Vec<(usize, usize)>, inserts: Vec<(usize, String)>, imports: String) -> String {
    let mut events: Vec<(usize, usize, String)> = Vec::new();
    for (s, e) in blanks {
        events.push((s, e, " ".repeat(e - s)));
    }
    for (at, text) in inserts {
        events.push((at, at, text));
    }
    events.sort_by_key(|e| (e.0, e.1));
    let mut out = String::with_capacity(src.len() + 1024);
    let mut cursor = 0;
    let mut pending = Some(imports);
    for (s, e, text) in events {
        out.push_str(&src[cursor..s]);
        if s == e {
            out.push_str(&pending.take().unwrap_or_default());
        }
        out.push_str(&text);
        cursor = e;
    }
    out.push_str(&src[cursor..]);
    out
}
