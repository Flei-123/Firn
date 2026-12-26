// SPDX-License-Identifier: MPL-2.0
//! Error sets and error unions `E!T` — SPEC §5.1 (`L7`, the normal way).
//!
//!  * `parse.rs`   — `error` declarations, `E!T`, `try`, `catch` handlers
//!  * `declare.rs` — registration at the type context, union layout, enum views
//!  * `check.rs`   — type check of constructors, `try`, `catch`, `==`, coercion
//!  * `show.rs`    — the type description behind `f"{e}"`
//!  * `entry.rs`   — `fn main() -> E!()`
//!
//! The lowering to FIR stands in `lower_errors/`.
//!
//! ## Memory layout (binding)
//!
//! ```text
//! error IoError { NotFound, Closed }         // codes 1, 2; 0 = success
//! IoError           -> struct { __err: u32 }
//! IoError!i32       -> struct { __err: u32, __val: i32 }
//!
//! error FileError { NotFound(str), Denied }  // a set with data IS an enum
//! FileError         -> enum, tag = code (1-based), payload as for every enum
//! FileError!i32     -> tag 0 + __val, or tag 1.. + the payload of the set
//! ```
//!
//! An error value always stands at the start of its union, at the same offsets:
//! taking the error out of a union is reading its first `size(E)` bytes.
//! A union is `#[must_consume]`.

mod check;
mod declare;
pub(crate) mod entry;
mod parse;
pub(crate) mod pattern;
pub(crate) mod show;

use std::cell::RefCell;

use crate::ast::{ExprId, TypeExpr};
use crate::diag::Span;
use crate::fx::HashMap;
use crate::types::Type;

pub(crate) use check::{hook_binary, hook_call, hook_coerce};
pub(crate) use declare::{
    declare_error_sets, enum_view, hook_resolve_ty, set_view_by_name, union_type,
};
pub(crate) use parse::{
    hook_catch, hook_item, hook_primary, hook_type, pending_derive, pending_inner,
    set_pending_inner,
};

/// Internal call name of a `try` expression. It contains `#`, so it can
/// never be an identifier out of the source text.
pub(crate) const TRY_NAME: &str = "__try#";
/// Internal call name of a `catch` expression.
pub(crate) const CATCH_NAME: &str = "__catch#";
/// Prefix of the placeholder type name between parser and type checker.
const TY_PREFIX: &str = "__eu#";
/// Size of an error value of a set without data: the code alone.
pub(crate) const CODE_SIZE: u64 = 4;

/// Where the tag of an error set or union seen as an enum lies: the code at 0.
fn code_tag() -> Option<crate::match_shape::TagSlot> {
    Some(crate::match_shape::TagSlot { offset: 0, ty: crate::types::Type::U32 })
}

// ----------------------------------------------------------------- Data model

#[derive(Clone, Debug)]
struct ErrSet {
    name: String,
    span: Span,
    /// variant names in declaration order; code = index + 1.
    variants: Vec<String>,
    /// at least one variant carries data: the set is registered as an enum
    has_data: bool,
    /// index into `TypeCtx::structs` (`usize::MAX` while not registered)
    struct_idx: usize,
}

/// One concrete error union `E!T`.
#[derive(Clone, Debug)]
pub(crate) struct UnionInfo {
    pub(crate) set: String,
    /// index of the struct in `types::TypeCtx`
    pub(crate) struct_idx: usize,
    /// `Type::Void` for `E!()`
    pub(crate) val_ty: Type,
    pub(crate) val_off: u64,
    pub(crate) size: u64,
    pub(crate) align: u64,
    /// size of the error value that stands at the start of the union
    pub(crate) err_size: u64,
}

/// Which implicit conversion is needed at a `return`/`let`/assignment place
/// (SPEC §5.1: no `ok(...)` ceremony).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoerceKind {
    /// `return value` — success case, `__err = 0`
    FromValue,
    /// `return IoError::NotFound` — error case
    FromError,
}

#[derive(Clone, Debug)]
pub(crate) struct CoerceInfo {
    pub(crate) kind: CoerceKind,
    pub(crate) union: UnionInfo,
}

/// `try` across two sets: the error becomes the payload of one variant.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wrap {
    pub(crate) tag: i128,
    /// offset of the payload inside the outer error value
    pub(crate) offset: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct TryInfo {
    /// Error union of the operand. The error union of the surrounding function
    /// is settled as its return type (`Lower::sret`).
    pub(crate) inner: UnionInfo,
    pub(crate) wrap: Option<Wrap>,
}

#[derive(Clone, Debug)]
pub(crate) struct CatchInfo {
    pub(crate) inner: UnionInfo,
}

#[derive(Default)]
struct Registry {
    sets: Vec<ErrSet>,
    by_name: HashMap<String, usize>,
    /// type entries `E!T` that the parser cannot resolve yet
    pending: Vec<(String, Span, TypeExpr)>,
    unions: Vec<UnionInfo>,
    by_struct: HashMap<usize, usize>,
    /// struct index of an error set -> index into `sets`
    set_by_struct: HashMap<usize, usize>,
    /// `catch |e| …` — name of the binding per `catch` expression
    catch_bind: HashMap<ExprId, String>,
    coerce: HashMap<ExprId, CoerceInfo>,
    tries: HashMap<ExprId, TryInfo>,
    catches: HashMap<ExprId, CatchInfo>,
}

thread_local! {
    static REG: RefCell<Registry> = RefCell::new(Registry::default());
    /// Is `sema::collect_structs` running right now? Struct layouts are not
    /// yet computed there, so an error union over a struct could not be laid
    /// out correctly (see `hook_struct_phase`).
    static IN_STRUCTS: RefCell<bool> = const { RefCell::new(false) };
}

/// `// HOOK fehlerunionen` in `sema::collect_structs`: marks the phase in
/// which the struct layouts are not settled yet.
pub(crate) fn hook_struct_phase(active: bool) {
    IN_STRUCTS.with(|f| *f.borrow_mut() = active);
}

fn in_struct_phase() -> bool {
    IN_STRUCTS.with(|f| *f.borrow())
}

/// Resets all registrations (one per compilation).
pub(crate) fn hook_reset() {
    REG.with(|r| *r.borrow_mut() = Registry::default());
}

// -------------------------------------------------------------------- Queries

fn set_by_name(name: &str) -> Option<ErrSet> {
    REG.with(|r| {
        let reg = r.borrow();
        reg.by_name.get(name).and_then(|i| reg.sets.get(*i)).cloned()
    })
}

/// Is this name a declared error set?
pub(crate) fn is_error_set_name(name: &str) -> bool {
    REG.with(|r| r.borrow().by_name.contains_key(name))
}

/// Does the set carry data (and is therefore laid out like an enum)?
pub(crate) fn has_data(name: &str) -> bool {
    set_by_name(name).is_some_and(|s| s.has_data)
}

/// Code of an error variant (from 1 upwards), if it exists.
pub(crate) fn variant_code(set: &str, variant: &str) -> Option<i128> {
    let s = set_by_name(set)?;
    s.variants.iter().position(|v| v == variant).map(|p| p as i128 + 1)
}

/// Error union for a struct index (side table like `enum_by_struct`).
pub(crate) fn union_by_struct(idx: usize) -> Option<UnionInfo> {
    REG.with(|r| {
        let reg = r.borrow();
        reg.by_struct.get(&idx).and_then(|i| reg.unions.get(*i)).cloned()
    })
}

/// Is this the internal name of a `try` or `catch` expression?
pub(crate) fn is_result_call(name: &str) -> bool {
    name == TRY_NAME || name == CATCH_NAME
}

/// Success type of an error union (for the preview in `sema::probe_d`).
pub(crate) fn success_type(t: &Type) -> Option<Type> {
    union_of(t).map(|u| u.val_ty)
}

/// Error union for a type.
pub(crate) fn union_of(t: &Type) -> Option<UnionInfo> {
    match t {
        Type::Struct(i) => union_by_struct(*i),
        _ => None,
    }
}

/// Is `t` the union `E!()`: success without a value?
pub(crate) fn is_unit_union(t: &Type) -> bool {
    union_of(t).is_some_and(|u| u.val_ty == Type::Void)
}

/// Name of the error set when `t` is a pure error value.
pub(crate) fn error_set_of(t: &Type) -> Option<String> {
    let idx = match t {
        Type::Struct(i) => *i,
        _ => return None,
    };
    REG.with(|r| {
        let reg = r.borrow();
        reg.set_by_struct
            .get(&idx)
            .and_then(|i| reg.sets.get(*i))
            .map(|s| s.name.clone())
    })
}

/// Type of an error set (the pure error value).
pub(crate) fn set_type(name: &str) -> Option<Type> {
    let s = set_by_name(name)?;
    (s.struct_idx != usize::MAX).then_some(Type::Struct(s.struct_idx))
}

pub(crate) fn coerce_of(id: ExprId) -> Option<CoerceInfo> {
    REG.with(|r| r.borrow().coerce.get(&id).cloned())
}

pub(crate) fn try_of(id: ExprId) -> Option<TryInfo> {
    REG.with(|r| r.borrow().tries.get(&id).cloned())
}

/// Name of the error binding of a `catch |e| …`.
pub(crate) fn catch_bind(id: ExprId) -> Option<String> {
    REG.with(|r| r.borrow().catch_bind.get(&id).cloned())
}

pub(crate) fn catch_of(id: ExprId) -> Option<CatchInfo> {
    REG.with(|r| r.borrow().catches.get(&id).cloned())
}
