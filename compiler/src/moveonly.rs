use crate::types::{Type, TypeCtx};
use std::sync::atomic::{AtomicBool, Ordering};

const MOVE_ONLY_PREFIXES: &[&str] = &["Vec__"];
const MOVE_ONLY_NAMES: &[&str] = &["rt__Buf"];
/// A struct with such a field is never copied: a second lock, atomic or thread handle
/// would be an independent one (lib/std/sync.fi, lib/std/thread.fi).
const MOVE_ONLY_FIELD: &str = "owned_word";

/// `vec.bits_take[T](p)` reads a value bitwise out of `*p`; its caller vouches that nobody
/// uses that memory as a value again. The only function that may move out of a pointer.
const BITS_TAKE: &str = "bits_take__";
/// Methods of `Option[T]` that hand the payload out although they take `*self`.
const PAYLOAD_TAKERS: (&str, &[&str]) = ("Option__", &["unwrap", "unwrap_or", "or"]);

pub(crate) fn takes_bits(function: &str) -> bool {
    function.starts_with(BITS_TAKE)
}

/// `sync.bits_put[T](p, v)` writes `v` over raw memory and takes it over: its
/// parameter is not dropped when the function returns.
pub(crate) fn puts_bits(function: &str) -> bool {
    function.starts_with("bits_put__")
}

/// Holds a lock or atomic word somewhere by value: such a `static` cannot be read-only.
pub(crate) fn has_owned_word(tcx: &TypeCtx, t: &Type, depth: u32) -> bool {
    if depth > 32 {
        return false;
    }
    match t {
        Type::Struct(i) => tcx.structs.get(*i).is_some_and(|s| {
            s.field(MOVE_ONLY_FIELD).is_some() || s.fields.iter().any(|f| has_owned_word(tcx, &f.ty, depth + 1))
        }),
        Type::Array(inner, _) => has_owned_word(tcx, inner, depth + 1),
        _ => false,
    }
}

pub(crate) fn takes_payload(function: &str) -> bool {
    let (owner, methods) = PAYLOAD_TAKERS;
    function.starts_with(owner) && function.rsplit_once("__").is_some_and(|(_, m)| methods.contains(&m))
}

pub(crate) const ALLOWED: &str = "off, vec";

static VEC_MOVES: AtomicBool = AtomicBool::new(true);

pub(crate) fn parse(v: &str) -> Option<bool> {
    match v {
        "off" => Some(false),
        "vec" => Some(true),
        _ => None,
    }
}

pub(crate) fn set_enabled(on: bool) {
    VEC_MOVES.store(on, Ordering::Relaxed);
}

pub(crate) fn enabled() -> bool {
    VEC_MOVES.load(Ordering::Relaxed)
}

pub(crate) fn is_move_only(tcx: &TypeCtx, t: &Type, depth: u32) -> bool {
    if depth > 32 {
        return false;
    }
    match t {
        Type::Struct(i) => match tcx.structs.get(*i) {
            Some(s) => {
                MOVE_ONLY_PREFIXES.iter().any(|p| s.name.starts_with(p))
                    || MOVE_ONLY_NAMES.contains(&s.name.as_str())
                    || s.field(MOVE_ONLY_FIELD).is_some()
                    || s.fields.iter().any(|f| is_move_only(tcx, &f.ty, depth + 1))
            }
            None => false,
        },
        Type::Array(inner, _) => is_move_only(tcx, inner, depth + 1),
        _ => false,
    }
}
