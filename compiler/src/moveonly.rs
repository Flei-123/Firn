use crate::types::{Type, TypeCtx};
use std::sync::atomic::{AtomicBool, Ordering};

const MOVE_ONLY_PREFIXES: &[&str] = &["Vec__"];
const MOVE_ONLY_NAMES: &[&str] = &["rt__Buf"];

/// `vec.bits_take[T](p)` reads a value bitwise out of `*p`; its caller vouches that nobody
/// uses that memory as a value again. The only function that may move out of a pointer.
const BITS_TAKE: &str = "bits_take__";
/// Methods of `Option[T]` that hand the payload out although they take `*self`.
const PAYLOAD_TAKERS: (&str, &[&str]) = ("Option__", &["unwrap", "unwrap_or", "or"]);

pub(crate) fn takes_bits(function: &str) -> bool {
    function.starts_with(BITS_TAKE)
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
                    || s.fields.iter().any(|f| is_move_only(tcx, &f.ty, depth + 1))
            }
            None => false,
        },
        Type::Array(inner, _) => is_move_only(tcx, inner, depth + 1),
        _ => false,
    }
}
