use crate::ast::TypeExpr;
use crate::diag::Span;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Off,
    Warn,
    Error,
}

pub(crate) const ALLOWED: &str = "off, warn, error";

// No `--unsafe=` on the command line: an error, but only for the program's own files.
const DEFAULT_ERROR: u8 = 3;

static MODE: AtomicU8 = AtomicU8::new(DEFAULT_ERROR);

static USER_FILES: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

static GENERATED_FILES: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

static SCOPE: Mutex<Vec<String>> = Mutex::new(Vec::new());

static UNSAFE_FNS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

// Callee name -> which parameters take a lent address although their type is a
// plain pointer (`*self`, `&self`, `inout`). `&T` parameters show it in the type.
static LENT_PARAMS: Mutex<Option<HashMap<String, Vec<bool>>>> = Mutex::new(None);

static MARKED: Mutex<Option<HashSet<(u32, u32, u32)>>> = Mutex::new(None);

pub(crate) fn parse(v: &str) -> Option<Mode> {
    match v {
        "off" => Some(Mode::Off),
        "warn" => Some(Mode::Warn),
        "error" => Some(Mode::Error),
        _ => None,
    }
}

pub(crate) fn set_mode(m: Mode) {
    let v = match m {
        Mode::Off => 0,
        Mode::Warn => 1,
        Mode::Error => 2,
    };
    MODE.store(v, Ordering::Relaxed);
}

pub(crate) fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        1 => Mode::Warn,
        2 | DEFAULT_ERROR => Mode::Error,
        _ => Mode::Off,
    }
}

fn key(s: Span) -> (u32, u32, u32) {
    (s.file, s.line, s.col)
}

pub(crate) fn mark(block_span: Span) {
    let mut g = MARKED.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashSet::new).insert(key(block_span));
}

pub(crate) fn is_marked(block_span: Span) -> bool {
    let g = MARKED.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.contains(&key(block_span)))
}

pub(crate) fn register_fn(name: &str) {
    let mut g = UNSAFE_FNS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashSet::new).insert(name.to_string());
}

pub(crate) fn register_lent_params(name: &str, lent: Vec<bool>) {
    if !lent.contains(&true) {
        return;
    }
    let mut g = LENT_PARAMS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).insert(name.to_string(), lent);
}

pub(crate) fn is_lent_param(name: &str, index: usize) -> bool {
    let g = LENT_PARAMS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|m| m.get(name).is_some_and(|l| l.get(index) == Some(&true)))
}

pub(crate) fn is_unsafe_fn(name: &str) -> bool {
    let g = UNSAFE_FNS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.contains(name))
}

/// The target type of a cast the compiler writes itself: it has no position,
/// which no type spelled in a source file can lack.
pub(crate) fn generated_type(name: &str) -> TypeExpr {
    TypeExpr::Named(name.to_string(), Span::none())
}

pub(crate) fn is_generated_type(t: &TypeExpr) -> bool {
    t.span() == Span::none()
}

pub(crate) const CALL_SITE: &str = "a call of an unsafe fn";
pub(crate) const LEND_SITE: &str = "lending a raw pointer to a reference parameter or receiver";

pub(crate) fn site_message(what: &str) -> String {
    format!("{} is only allowed inside an 'unsafe' block or 'unsafe fn'", what)
}

pub(crate) fn add_scope(prefix: &str) {
    let mut g = SCOPE.lock().unwrap_or_else(|e| e.into_inner());
    g.push(prefix.to_string());
}

pub(crate) fn set_user_files(ids: HashSet<u32>) {
    *USER_FILES.lock().unwrap_or_else(|e| e.into_inner()) = Some(ids);
}

/// Does the file belong to the program being built (libraries and dependencies do not)?
pub(crate) fn is_user_file(file: u32) -> bool {
    let g = USER_FILES.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_none_or(|s| s.contains(&file))
}

fn covered_by_default(file: u32) -> bool {
    if MODE.load(Ordering::Relaxed) != DEFAULT_ERROR {
        return true;
    }
    let g = USER_FILES.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.contains(&file))
}

/// Source text the compiler wrote itself, never reported.
pub(crate) fn mark_generated_file(id: u32) {
    let mut g = GENERATED_FILES.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashSet::new).insert(id);
}

fn is_generated_file(id: u32) -> bool {
    let g = GENERATED_FILES.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|s| s.contains(&id))
}

pub(crate) fn in_scope(id: u32, file: &str) -> bool {
    if is_generated_file(id) || !covered_by_default(id) {
        return false;
    }
    let g = SCOPE.lock().unwrap_or_else(|e| e.into_inner());
    g.is_empty() || g.iter().any(|p| file.contains(p.as_str()))
}
