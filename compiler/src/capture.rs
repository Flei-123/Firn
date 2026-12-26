// SPDX-License-Identifier: MPL-2.0
//! What a closure captures, how, and where its record lies (r673, r1743-r1745).
//!
//! | closure                                   | record      | copyable value | changed in the body | owner (`Vec`, `drop`)    |
//! |-------------------------------------------|-------------|----------------|---------------------|--------------------------|
//! | stays in its function (closure_escape.rs) | frame       | copied         | borrowed            | borrowed                 |
//! | may leave it, or `gc |..|`                | GC object   | copied         | error               | moved (`drop`: an error) |
//!
//! "Changed" = assigned, `&x` / `inout x`, or the receiver of a `*mut self` method. A copy is
//! taken when the closure is created, so a later assignment to the variable is not seen; only
//! a variable the body changes itself is shared. A borrow is the address of the variable. It
//! cannot dangle, because the closure stays inside the function that owns the variable.
//!
//! Record: word 0 = code address, then one field per capture in the layout of a struct.

use crate::ast::{Expr, ExprKind, LambdaDecl, UnOp};
use crate::diag::Span;
use crate::fir::{Op, Val};
use crate::lower::Lower;
use crate::sema::Checker;
use crate::types::Type;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Copy,
    /// the record holds the address of the variable; `changed` = the body writes it
    Borrow { changed: bool },
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    /// no captures: one word in `.rodata`
    Static,
    Frame,
    Heap,
    /// raw memory, owned by the thread that runs the closure (thread_closure.rs)
    Thread,
}

#[derive(Clone, Debug)]
pub(crate) struct Capture {
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) off: u64,
    pub(crate) mode: Mode,
}

/// Everything the later stages need to know about one closure.
#[derive(Clone, Debug)]
pub(crate) struct ClosureInfo {
    pub(crate) captures: Vec<Capture>,
    pub(crate) storage: Storage,
    pub(crate) size: u64,
    pub(crate) align: u64,
    /// type tag of the GC class, 0 unless `Storage::Heap`
    pub(crate) tid: u64,
}

impl ClosureInfo {
    fn empty() -> ClosureInfo {
        ClosureInfo { captures: Vec::new(), storage: Storage::Static, size: 0, align: 8, tid: 0 }
    }
}

struct Found {
    name: String,
    ty: Type,
    changed: bool,
}

/// One closure body being checked (`Checker::capture_frames`).
pub(crate) struct Frame {
    /// depth of the scope stack where the closure begins; a name below it is a capture
    base: usize,
    stays: bool,
    /// the body of `thread.scope`: what was declared below it outlives the scope's threads
    scope_body: bool,
    found: Vec<Found>,
}

impl Frame {
    pub(crate) fn new(base: usize, d: &LambdaDecl) -> Frame {
        Frame { base, stays: stays(d), scope_body: crate::thread_closure::is_scope_body(d.id), found: Vec::new() }
    }
}

fn stays(d: &LambdaDecl) -> bool {
    match crate::thread_closure::mode_of(d.id) {
        Some(mode) => mode == crate::thread_closure::Mode::Scoped,
        None => !d.heap && crate::closure_escape::stays(d.id),
    }
}

/// A value of this type has an owner: copying it into a record would make a second one.
fn owns(ck: &Checker, t: &Type) -> bool {
    matches!(t, Type::Struct(_) | Type::Array(..))
        && (has_drop(ck, t) || crate::moveonly::enabled() && crate::moveonly::is_move_only(&ck.tcx, t, 0))
}

fn has_drop(ck: &Checker, t: &Type) -> bool {
    crate::moves::nontrivial_in(&ck.tcx, &crate::moves::drop_types(&ck.tcx, &ck.fns), t, 0)
}

/// Records the use of `name` inside the closure bodies around it, once, in the order of first use.
pub(crate) fn note_use(ck: &mut Checker, name: &str) {
    if ck.capture_frames.is_empty() {
        return;
    }
    let Some((depth, ty)) = ck.lookup_var_at(name).map(|(d, v)| (d, v.ty)) else { return };
    for f in ck.capture_frames.iter_mut() {
        if depth < f.base && !f.found.iter().any(|x| x.name == name) {
            f.found.push(Found { name: name.to_string(), ty: ty.clone(), changed: false });
        }
    }
}

/// Is this name captured by the closure being checked?
fn is_captured(ck: &Checker, name: &str) -> bool {
    match (ck.capture_frames.last(), ck.lookup_var_at(name)) {
        (Some(f), Some((d, _))) => d < f.base,
        _ => false,
    }
}

/// The body changes the captured `name`. `false` = the change would only reach a copy.
fn note_change(ck: &mut Checker, name: &str) -> bool {
    note_use(ck, name);
    let Some((depth, ty)) = ck.lookup_var_at(name).map(|(d, v)| (d, v.ty)) else { return true };
    let owned = owns(ck, &ty);
    let mut visible = true;
    for f in ck.capture_frames.iter_mut().filter(|f| depth < f.base) {
        visible &= f.stays || owned;
        f.found.iter_mut().filter(|x| x.name == name).for_each(|x| x.changed = true);
    }
    visible
}

fn error_shared_change(ck: &mut Checker, name: &str, at: Span) {
    ck.dg.error_note(
        at,
        format!("'{}' is shared between threads and cannot be changed by a thread closure", name),
        "share it through a 'Mutex' or an 'Atomic' (std.sync), or let the thread return the value",
    );
}

fn error_change(ck: &mut Checker, name: &str, at: Span) {
    ck.dg.error_note(
        at,
        format!("'{}' is captured by value and cannot be assigned inside the closure", name),
        "this closure can leave its function; capture a pointer or a Gc[T] if the change is meant to be visible outside",
    );
}

/// `place` is written or lent as a whole. `false` = refused, already reported.
pub(crate) fn check_write(ck: &mut Checker, place: &Expr) -> bool {
    let Some((name, at)) = place_root(ck, place) else { return true };
    let visible = !is_captured(ck, name) || note_change(ck, name);
    if !visible {
        error_change(ck, name, at);
    }
    visible
}

/// `x.m(..)` with a `*mut self` method and a captured aggregate `x`.
pub(crate) fn check_receiver(ck: &mut Checker, recv: &Expr) {
    let Some((name, _)) = place_root(ck, recv) else { return };
    let aggregate = ck.lookup_var(name).is_some_and(|v| matches!(v.ty, Type::Struct(_) | Type::Array(..)));
    if aggregate {
        check_write(ck, recv);
    }
}

/// The variable `e` is a part of; `None` behind a pointer, where nothing of the variable changes.
fn place_root<'e>(ck: &Checker, e: &'e Expr) -> Option<(&'e str, Span)> {
    match &e.kind {
        ExprKind::Ident(n) => Some((n, e.span)),
        ExprKind::Field(b, ..) | ExprKind::Index(b, _) => {
            let behind = ck.expr_types.get(b.id as usize).is_some_and(|t| t.is_ptr());
            (!behind).then(|| place_root(ck, b)).flatten()
        }
        _ => None,
    }
}

/// `v.each(|x| v.push(x))`: the call works on `v` while the closure changes it.
pub(crate) fn check_call(ck: &mut Checker, is_method: bool, args: &[Expr]) {
    for a in args {
        let Some(info) = crate::closure_escape::argument_closure(a).and_then(crate::fnval::closure_info) else { continue };
        for c in info.captures.iter().filter(|c| c.mode == Mode::Borrow { changed: true }) {
            let lent = args.iter().enumerate().find(|(i, x)| {
                let place = match &x.kind {
                    ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => inner,
                    _ if *i == 0 && is_method && matches!(c.ty, Type::Struct(_) | Type::Array(..)) => *x,
                    _ => return false,
                };
                place_root(ck, place).is_some_and(|(name, _)| name == c.name)
            });
            if let Some((_, x)) = lent {
                ck.dg.error_note(
                    x.span,
                    format!("'{}' is changed by the closure while this call works on it", c.name),
                    "collect the changes in another variable and apply them after the call",
                );
            }
        }
    }
}

/// The threads of a scope are joined after its body: only what was declared outside the
/// body still lives then. Spawned from a plain function, nothing does.
fn outlives_scope(ck: &Checker, name: &str) -> bool {
    let base = ck.capture_frames.iter().rev().find(|f| f.scope_body).map_or(0, |f| f.base);
    ck.lookup_var_at(name).is_some_and(|(depth, _)| depth < base)
}

fn error_short_lived(ck: &mut Checker, name: &str, at: Span) {
    ck.dg.error_note(
        at,
        format!("'{name}' ends before the threads of the scope are joined and cannot be changed by one of them"),
        "declare it before 'thread.scope'",
    );
}

/// Decides mode and storage and lays the record out. `None` = an error was reported.
pub(crate) fn finish(ck: &mut Checker, d: &LambdaDecl, frame: Frame, class: &str) -> Option<ClosureInfo> {
    if frame.found.is_empty() {
        return Some(ClosureInfo::empty());
    }
    let thread = crate::thread_closure::mode_of(d.id).is_some();
    let scoped = crate::thread_closure::mode_of(d.id) == Some(crate::thread_closure::Mode::Scoped);
    let mut captures: Vec<Capture> = Vec::new();
    for f in frame.found {
        let owned = owns(ck, &f.ty);
        let borrows = frame.stays && (!scoped || outlives_scope(ck, &f.name));
        if scoped && !borrows && f.changed {
            error_short_lived(ck, &f.name, d.span);
            return None;
        }
        let mode = match (borrows, owned) {
            (true, _) if owned || f.changed => Mode::Borrow { changed: f.changed },
            (false, true) => Mode::Move,
            _ => Mode::Copy,
        };
        if thread && mode == (Mode::Borrow { changed: true }) {
            error_shared_change(ck, &f.name, d.span);
            return None;
        }
        if mode == Mode::Move && !thread && has_drop(ck, &f.ty) {
            ck.dg.error_note(
                d.span,
                format!("a closure that can leave its function cannot own '{}' of type {}", f.name, ck.tcx.name_of(&f.ty)),
                "its record is a GC object, and nothing would call the 'drop' of the value; pass a pointer or a Gc[T]",
            );
            return None;
        }
        captures.push(Capture { name: f.name, ty: f.ty, off: 0, mode });
    }
    let fields: Vec<Type> = captures.iter().map(field_type).collect();
    let storage = match (thread, frame.stays) {
        (true, _) => Storage::Thread,
        (false, true) => Storage::Frame,
        (false, false) => Storage::Heap,
    };
    if storage == Storage::Heap && !d.heap && !crate::gc::runtime_active() {
        error_no_heap(ck, d, &captures);
        return None;
    }
    let (tid, sidx) = match storage {
        Storage::Heap => crate::gc::declare_capture_class(ck, class, &fields),
        _ => (0, crate::gc::declare_record(ck, class, &fields)),
    };
    let record = ck.tcx.structs.get(sidx)?;
    let (size, align) = (record.size, record.align);
    for (c, f) in captures.iter_mut().zip(record.fields.iter().skip(1)) {
        c.off = f.offset;
    }
    Some(ClosureInfo { captures, storage, size, align, tid })
}

fn field_type(c: &Capture) -> Type {
    match c.mode {
        Mode::Borrow { .. } => Type::ptr(c.ty.clone(), true),
        _ => c.ty.clone(),
    }
}

fn error_no_heap(ck: &mut Checker, d: &LambdaDecl, captures: &[Capture]) {
    let names: Vec<String> = captures.iter().map(|c| format!("'{}'", c.name)).collect();
    ck.dg.error_note(
        d.span,
        format!("this closure captures {} and needs the GC heap, which this build does not have", names.join(", ")),
        "a closure that stays in its function needs no heap: pass it directly to a parameter that is only called; else capture nothing, or pass the state as an explicit `*mut Ctx` parameter",
    );
}

/// Stores the captured values behind the code address of the record `rec`.
pub(crate) fn fill(lo: &mut Lower, rec: Val, info: &ClosureInfo, span: Span) -> Option<()> {
    for c in &info.captures {
        let slot = match lo.lookup(&c.name) {
            Some(s) => s,
            None => return lo.ice(span, "captured value without a slot"),
        };
        let field = lo.field_addr_at(rec, c.off);
        match (c.mode, crate::lower::scalar_fty_pub(&c.ty)) {
            (Mode::Borrow { .. }, _) => lo.store(crate::fir::FTy::Ptr, field, slot),
            (_, Some(ft)) => {
                let v = lo.load(ft, slot);
                lo.store(ft, field, v);
            }
            (_, None) => {
                let (size, _) = lo.size_align(&c.ty);
                lo.push_void(crate::fir::FTy::Void, Op::CopyMem { dst: field, src: slot, size });
            }
        }
        // the record owns it now: the variable is not dropped a second time
        if c.mode == Mode::Move {
            lo.moved_slots.insert(slot);
        }
    }
    Some(())
}

/// Inside the closure body: the captured names stand for their field in the record `env`,
/// or for the variable it points at.
pub(crate) fn declare_names(lo: &mut Lower, env: Val, captures: Vec<Capture>) {
    for c in captures {
        let field = lo.field_addr_at(env, c.off);
        let place = match c.mode {
            Mode::Borrow { .. } => lo.load(crate::fir::FTy::Ptr, field),
            _ => field,
        };
        lo.declare_ty(&c.name, place, c.ty);
    }
}
