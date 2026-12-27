// SPDX-License-Identifier: MPL-2.0
use crate::method_modules::METHOD_MODULES;
use crate::prelude_format;
use std::sync::atomic::{AtomicBool, Ordering};

static DISABLED: AtomicBool = AtomicBool::new(false);

const KERNEL_MARK: &str = "profile kernel";
const DEBUG_HOLE: &str = ":?}";
const STD_IO_IMPORT: &str = "std.io as __std_io";
const MODULE_NAMES: [(&str, &str); 3] = [("parse", "std.parse"), ("format", "std.format"), ("chars", "std.chars")];
const WRAPPERS: [(&str, &str); 4] = [
    ("println", "fn println(s: str) { __std_io.print_line(s) }"),
    ("print", "fn print(s: str) { __std_io.print(s) }"),
    ("eprintln", "fn eprintln(s: str) { __std_io.eprint_line(s) }"),
    ("readln", "fn readln() -> str { return __std_io.read_line() }"),
];

/// Names of the calls the compiler may answer with a generated wrapper.
pub(crate) const WRAPPER_CALLS: [&str; 5] = ["println", "print", "eprintln", "readln", "format"];

pub(crate) fn is_disabled() -> bool {
    DISABLED.load(Ordering::Relaxed)
}

pub fn disable() {
    DISABLED.store(true, Ordering::Relaxed);
}

#[derive(Default)]
struct Usage {
    dotted: usize,
    called: usize,
    other: usize,
    declared: usize,
}

#[derive(Default)]
struct Scan {
    names: std::collections::HashMap<String, Usage>,
    imported: Vec<String>,
    to_str_receivers: Vec<String>,
    declares_to_str_method: bool,
    format_calls: Vec<usize>,
}

pub(crate) fn is_ident_byte(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric()
}

pub(crate) fn skip_line(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i] != b'\n' {
        i += 1;
    }
    i
}

pub(crate) fn skip_block(b: &[u8], mut i: usize) -> usize {
    while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
        i += 1;
    }
    (i + 2).min(b.len())
}

/// Behind the string or character literal whose opening quote is at `i`.
pub(crate) fn skip_quoted(b: &[u8], mut i: usize, quote: u8) -> usize {
    if quote == b'"' {
        if let Some(end) = crate::longstr::skip_long(b, i) {
            return end;
        }
        if crate::holes::opens_fstring(b, i) {
            if let Some(end) = crate::holes::literal_end(b, i, true) {
                return end;
            }
        }
    }
    i += 1;
    while i < b.len() && b[i] != quote && b[i] != b'\n' {
        if b[i] == b'\\' {
            i += 1;
        }
        i += 1;
    }
    (i + 1).min(b.len())
}

pub(crate) fn next_non_space(b: &[u8], mut i: usize) -> Option<u8> {
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    b.get(i).copied()
}

pub(crate) fn read_import_path(b: &[u8], mut i: usize) -> (Option<String>, usize) {
    let mut last = None;
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        let start = i;
        while i < b.len() && is_ident_byte(b[i]) {
            i += 1;
        }
        if start == i {
            break;
        }
        last = Some(String::from_utf8_lossy(&b[start..i]).to_string());
        if b.get(i) != Some(&b'.') {
            break;
        }
        i += 1;
    }
    (last, i)
}

fn receiver_before(src: &str, start: usize) -> String {
    let b = src.as_bytes();
    let mut j = start;
    while j > 0 && b[j - 1].is_ascii_whitespace() {
        j -= 1;
    }
    j = j.saturating_sub(1);
    let end = j;
    while j > 0 && is_ident_byte(b[j - 1]) {
        j -= 1;
    }
    src[j..end].to_string()
}

impl Scan {
    fn calls_to_str_method(&self) -> bool {
        self.to_str_receivers.iter().any(|r| r.is_empty() || !self.imported.contains(r))
    }
}

fn is_method_declaration(b: &[u8], mut i: usize) -> bool {
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    if b.get(i) != Some(&b'(') {
        return false;
    }
    i += 1;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    b.get(i) == Some(&b'*') || b[i..].starts_with(b"self")
}

fn note_ident(scan: &mut Scan, name: &str, prev_dot: bool, prev_word: &str, next: Option<u8>) {
    if name == "to_str" {
        return;
    }
    if prev_dot {
        return;
    }
    let usage = scan.names.entry(name.to_string()).or_default();
    if prev_word == "fn" {
        usage.declared += 1;
    } else if next == Some(b'.') {
        usage.dotted += 1;
    } else if next == Some(b'(') {
        usage.called += 1;
    } else {
        usage.other += 1;
    }
}

fn scan_source(src: &str) -> Scan {
    let mut scan = Scan::default();
    scan_range(src, 0, src.len(), &mut scan);
    scan
}

// f-string holes are code: `f"{n.to_str()}"` needs the same std modules as the
// bare call.
fn scan_holes(src: &str, from: usize, to: usize, scan: &mut Scan) {
    let b = src.as_bytes();
    let mut i = from;
    while i < to {
        if b[i] != b'{' {
            i += 1;
        } else if b.get(i + 1) == Some(&b'{') {
            i += 2;
        } else {
            let close = crate::holes::hole_end(&b[..to], i).unwrap_or(to);
            scan_range(src, i + 1, close, scan);
            i = close + 1;
        }
    }
}

fn is_fstring_quote(b: &[u8], i: usize) -> bool {
    b[i] == b'"' && i > 0 && b[i - 1] == b'f' && (i < 2 || !is_ident_byte(b[i - 2]))
}

fn scan_range(src: &str, from: usize, to: usize, scan: &mut Scan) {
    let b = &src.as_bytes()[..to];
    let mut prev_word = String::new();
    let mut prev_dot = false;
    let mut i = from;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            i = skip_line(b, i);
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = skip_block(b, i + 2);
        } else if c == b'"' || c == b'\'' {
            let end = skip_quoted(b, i, c);
            if is_fstring_quote(b, i) {
                scan_holes(src, i + 1, end - 1, scan);
            }
            i = end;
            prev_dot = false;
            prev_word.clear();
        } else if c == b'.' {
            prev_dot = true;
            i += 1;
        } else if is_ident_byte(c) && !c.is_ascii_digit() {
            let start = i;
            while i < b.len() && is_ident_byte(b[i]) {
                i += 1;
            }
            let name = &src[start..i];
            if name == "import" {
                let (last, end) = read_import_path(b, i);
                if let Some(l) = last {
                    scan.imported.push(l);
                }
                i = end;
                prev_word.clear();
            } else {
                if name == "to_str" && prev_dot {
                    scan.to_str_receivers.push(receiver_before(src, start));
                }
                if name == "to_str" && prev_word == "fn" && is_method_declaration(b, i) {
                    scan.declares_to_str_method = true;
                }
                if name == "format" && !prev_dot && prev_word != "fn" && next_non_space(b, i) == Some(b'(') {
                    scan.format_calls.push(start);
                }
                note_ident(scan, name, prev_dot, &prev_word, next_non_space(b, i));
                prev_word = name.to_string();
            }
            prev_dot = false;
        } else {
            if !c.is_ascii_whitespace() {
                prev_dot = false;
            }
            i += 1;
        }
    }
}

fn bare_only_dotted(usage: &Usage) -> bool {
    usage.dotted > 0 && usage.called == 0 && usage.other == 0 && usage.declared == 0
}

fn format_usable(usage: &Usage) -> bool {
    usage.dotted + usage.called > 0 && usage.other == 0 && usage.declared == 0
}

fn bare_only_called(usage: &Usage) -> bool {
    usage.called > 0 && usage.dotted == 0 && usage.other == 0 && usage.declared == 0
}

fn quick_reject(src: &str) -> bool {
    !(src.contains("to_str") || src.contains("parse") || src.contains("format") || src.contains("chars") || src.contains("print") || src.contains("readln") || src.contains(DEBUG_HOLE))
}

pub fn expand(src: &str) -> Option<String> {
    if DISABLED.load(Ordering::Relaxed) || is_kernel_source(src) {
        return None;
    }
    // HOOK fehlerunionen: `fn main() -> E!()` (errors/entry.rs)
    let entry = src.contains('!').then(|| crate::errors::entry::rename(src)).flatten();
    if entry.is_none() && quick_reject(src) {
        return None;
    }
    let src = entry.as_ref().map_or(src, |e| e.source.as_str());
    let scan = scan_source(src);
    let has = |m: &str| scan.imported.iter().any(|x| x == m);
    let mut imports: Vec<&str> = Vec::new();
    let mut wrappers: Vec<&str> = Vec::new();
    let format_ok = scan.names.get("format").is_some_and(format_usable);
    for (name, path) in MODULE_NAMES {
        let module = path.rsplit('.').next().unwrap_or(name);
        let usable = if name == "format" { format_ok } else { scan.names.get(name).is_some_and(bare_only_dotted) };
        if usable && !has(module) {
            imports.push(path);
        }
    }
    if src.contains(DEBUG_HOLE) && !has("derive") {
        imports.push("std.derive");
    }
    let rewrite_calls = format_ok && !scan.format_calls.is_empty();
    if rewrite_calls {
        wrappers.push(prelude_format::SHOW_WRAPPER);
    }
    for (name, text) in WRAPPERS {
        if scan.names.get(name).is_some_and(bare_only_called) {
            wrappers.push(text);
        }
    }
    wrappers.extend(entry.as_ref().map(|e| e.wrapper.as_str()));
    // Generated code reaches std.io through a reserved alias, so a user
    // module named `io` (`import libc.io`) can never be hit by accident.
    if !wrappers.is_empty() {
        imports.push(STD_IO_IMPORT);
    }
    if imports.is_empty() && wrappers.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(src.len() + 128);
    for p in imports {
        out.push_str("import ");
        out.push_str(p);
        out.push_str("; ");
    }
    if rewrite_calls {
        out.push_str(&prelude_format::rewrite(src, &scan.format_calls));
    } else {
        out.push_str(src);
    }
    if !wrappers.is_empty() {
        out.push('\n');
    }
    for w in wrappers {
        out.push_str(w);
        out.push('\n');
    }
    Some(out)
}

/// What a file does with the method `to_str`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToStr {
    Unused,
    Called,
    /// It declares the method or imports the module: nothing has to be added.
    Declared,
}

pub(crate) fn tostr_in(src: &str) -> ToStr {
    let aliased = crate::csalias::expand(src);
    let src = aliased.as_deref().unwrap_or(src);
    if DISABLED.load(Ordering::Relaxed) || is_kernel_source(src) || !src.contains("to_str") {
        return ToStr::Unused;
    }
    let scan = scan_source(src);
    if scan.declares_to_str_method || scan.imported.iter().any(|x| x == "tostr") {
        ToStr::Declared
    } else if scan.calls_to_str_method() {
        ToStr::Called
    } else {
        ToStr::Unused
    }
}

pub fn needs_tostr<'a>(sources: impl Iterator<Item = &'a str>) -> bool {
    let mut wanted = false;
    for src in sources {
        match tostr_in(src) {
            ToStr::Declared => return false,
            ToStr::Called => wanted = true,
            ToStr::Unused => {}
        }
    }
    wanted
}

pub(crate) fn is_kernel_source(src: &str) -> bool {
    src.contains(KERNEL_MARK)
}

/// Does a hosted program walk anything but a range? Such a loop may walk a text, whose
/// decoder lives in a module of its own.
pub(crate) fn walks_sequences<'a>(sources: impl Iterator<Item = &'a str>) -> bool {
    let sources: Vec<&str> = sources.collect();
    if DISABLED.load(Ordering::Relaxed) || sources.iter().any(|s| is_kernel_source(s)) {
        return false;
    }
    sources.iter().any(|s| has_sequence_loop(s.as_bytes()))
}

/// Behind the comment or literal that starts at `i`, `None` when none does.
fn skip_opaque(b: &[u8], i: usize) -> Option<usize> {
    match b[i] {
        b'/' if b.get(i + 1) == Some(&b'/') => Some(skip_line(b, i)),
        b'/' if b.get(i + 1) == Some(&b'*') => Some(skip_block(b, i + 2)),
        b'"' | b'\'' => Some(skip_quoted(b, i, b[i])),
        _ => None,
    }
}

fn is_word_at(b: &[u8], i: usize, word: &[u8]) -> bool {
    b[i..].starts_with(word)
        && (i == 0 || !is_ident_byte(b[i - 1]))
        && !b.get(i + word.len()).is_some_and(|&c| is_ident_byte(c))
}

fn has_sequence_loop(b: &[u8]) -> bool {
    let mut i = 0;
    let mut after_for = false;
    while i < b.len() {
        if let Some(next) = skip_opaque(b, i) {
            i = next;
            continue;
        }
        if is_word_at(b, i, b"for") {
            after_for = true;
        } else if b[i] == b'{' || b[i] == b'\n' {
            after_for = false;
        } else if after_for && is_word_at(b, i, b"in") {
            after_for = false;
            if !is_range(b, i + 2) {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Is what follows `in` a range: a `..` outside of brackets, before the body starts?
fn is_range(b: &[u8], mut i: usize) -> bool {
    let mut depth = 0usize;
    while i < b.len() {
        if let Some(next) = skip_opaque(b, i) {
            i = next;
            continue;
        }
        match b[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' if depth == 0 => return false,
            b')' | b']' => depth -= 1,
            b'{' | b'\n' if depth == 0 => return false,
            b'.' if depth == 0 && b.get(i + 1) == Some(&b'.') => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

const VEC_METHODS_MODULE: &str = "vecmethods";
const ITER_MODULE: &str = "iter";
const MAPITER_MODULE: &str = "mapiter";

pub fn needed_method_modules<'a>(sources: impl Iterator<Item = &'a str>) -> Vec<&'static str> {
    let mut wanted = vec![false; METHOD_MODULES.len()];
    let mut wants_parse = false;
    let mut wants_iter = false;
    let mut wants_mapiter = false;
    if DISABLED.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let sources: Vec<&str> = sources.collect();
    // A kernel build is one freestanding unit: its modules need not repeat
    // `profile kernel`, so one marked source keeps std out of the whole build.
    if sources.iter().any(|s| is_kernel_source(s)) {
        return Vec::new();
    }
    for src in sources {
        let aliased = crate::csalias::expand(src);
        let bytes = aliased.as_deref().unwrap_or(src).as_bytes();
        mark_method_calls(bytes, &mut wanted);
        if crate::in_scan::tests_membership(bytes) {
            mark_membership(&mut wanted);
        }
        wants_parse |= crate::parse_checked::calls_type_parse(bytes);
        wants_iter |= crate::in_scan::starts_chain(bytes);
        wants_mapiter |= crate::in_scan::walks_hashed(bytes);
    }
    let mut modules: Vec<&'static str> = METHOD_MODULES.iter().zip(wanted).filter(|(_, w)| *w).map(|((m, _), _)| *m).collect();
    if wants_parse {
        modules.push(crate::parse_checked::PARSE_MODULE);
    }
    if wants_iter {
        modules.push(ITER_MODULE);
    }
    if wants_mapiter {
        modules.push(MAPITER_MODULE);
    }
    modules
}

/// r677: `x in s` on a `str` is its method `contains` without the name standing there.
fn mark_membership(wanted: &mut [bool]) {
    for (k, (module, names)) in METHOD_MODULES.iter().enumerate() {
        if *module != VEC_METHODS_MODULE && names.contains(&"contains") {
            wanted[k] = true;
        }
    }
}

fn mark_method_calls(b: &[u8], wanted: &mut [bool]) {
    let aliases = crate::import_alias::import_aliases(b);
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'.' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < b.len() && is_ident_byte(b[end]) {
            end += 1;
        }
        if end > start && b.get(end) == Some(&b'(') && !crate::import_alias::receiver_is_import(b, i, &aliases) {
            let name = &b[start..end];
            for (k, (module, names)) in METHOD_MODULES.iter().enumerate() {
                let needs_function = *module == VEC_METHODS_MODULE && name != b"sum";
                if names.iter().any(|n| n.as_bytes() == name) && (!needs_function || crate::callback_arg::passes_function(b, end)) {
                    wanted[k] = true;
                }
            }
        }
        i = end.max(i + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn added(src: &str) -> String {
        expand(src).map(|t| t.replace(src, "")).unwrap_or_default()
    }

    #[test]
    fn method_calls_select_modules() {
        assert_eq!(needed_method_modules(["fn f() { let a = x.trim() }"].into_iter()), vec!["strmethods"]);
        // The name alone cannot tell a `str` from a `char` receiver, so both modules load.
        assert_eq!(needed_method_modules(["fn f() { let a = x.to_upper() }"].into_iter()), vec!["strmethods", "chars"]);
        assert_eq!(needed_method_modules(["fn f() { let a = x.sqrt() + s.trim() }"].into_iter()), vec!["nummethods", "strmethods"]);
        assert!(needed_method_modules(["fn f() { let a = sqrt(x) }"].into_iter()).is_empty());
        assert!(needed_method_modules(["profile kernel\nfn f() { x.sqrt() }"].into_iter()).is_empty());
        assert!(needed_method_modules(["profile kernel\nimport m", "fn f() { a.min(b) }"].into_iter()).is_empty());
        assert!(needed_method_modules(["import libc.proc\nfn f() { proc.split(a) }"].into_iter()).is_empty());
    }

    #[test]
    fn to_str_needs_a_use_and_no_own_declaration() {
        assert!(needs_tostr(["fn main() -> i32 { let s = a.to_str()\n return 0 }"].into_iter()));
        assert!(!needs_tostr(["fn main() -> i32 { return 0 }"].into_iter()));
        assert!(!needs_tostr(["import std.chars\nfn main() -> i32 { let s = chars.to_str(65)\n return 0 }"].into_iter()));
        assert!(needs_tostr(["fn main() -> i32 { let s = f(1).to_str()\n return 0 }"].into_iter()));
        assert!(!needs_tostr(["fn main() -> i32 { let s = a.to_str()\n return 0 }", "impl i32 { fn to_str(*self) -> str { return \"\" } }"].into_iter()));
        assert!(!needs_tostr(["import std.tostr\nfn main() -> i32 { let s = a.to_str()\n return 0 }"].into_iter()));
    }

    #[test]
    fn module_names_need_pure_dotted_use() {
        assert_eq!(added("fn main() -> i32 { return parse.to_i32(s) catch 0 }"), "import std.parse; ");
        assert_eq!(added("fn main() -> i32 { let parse = 1\n return parse.x }"), "");
        assert_eq!(added("import std.parse\nfn main() -> i32 { return parse.to_i32(s) catch 0 }"), "");
    }

    #[test]
    fn print_wrappers() {
        let a = added("fn main() -> i32 { println(\"x\")\n return 0 }");
        assert!(a.contains("import std.io as __std_io; ") && a.contains("fn println(s: str)"));
        assert_eq!(added("fn println(s: str) {}\nfn main() -> i32 { println(\"x\")\n return 0 }"), "");
        assert_eq!(added("import std.io\nfn main() -> i32 { io.print(\"x\")\n return 0 }"), "");
    }

    #[test]
    fn kernel_untouched() {
        assert_eq!(added("profile kernel\nfn main() -> i32 { println(\"x\")\n return 0 }"), "");
    }
}
