// SPDX-License-Identifier: MPL-2.0
//! Typed rewrites of operators that need the type of an operand, run in the
//! rounds of `optresolve.rs` so that every later pass sees ordinary nodes:
//!
//! * `a[i]` on a struct value: `*a.index_ref(i)` (a place) or `a.index(i)`
//! * `a[i] = v`, `a[i] op= v`: `a.set_index(i, v)`
//! * the key intrinsics of `std.map`: `__key_hash(k)` and `__scalar_type(x)`

use crate::ast::{BinOp, Block, Expr, ExprKind, Program, Stmt, UnOp};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::impls;
use crate::sema::FnSig;
use crate::types::{Type, TypeCtx};
use crate::unsafety::generated_type;
use std::cell::RefCell;

pub(crate) const KEY_HASH: &str = "__key_hash";
pub(crate) const SCALAR_TYPE: &str = "__scalar_type";
const INDEX: &str = "index";
const INDEX_REF: &str = "index_ref";
const SET_INDEX: &str = "set_index";
/// The function of `std.hash` behind the hash of a `str` key.
const HASH_BYTES: &str = "hash__hash_bytes";
/// Odd 64 bit constant (golden ratio) that separates the elements of a tuple.
const TUPLE_MIX: i128 = 0x9E37_79B9_7F4A_7C15;

thread_local! {
    /// Calls whose result the compiler dereferences itself: no `unsafe` needed.
    static PLACE_CALLS: RefCell<HashSet<u32>> = RefCell::new(HashSet::default());
}

pub(crate) fn is_generated_place(pointer: &Expr) -> bool {
    PLACE_CALLS.with(|s| s.borrow().contains(&pointer.id))
}

/// Can `e` be evaluated twice with the same value and no effect?
fn is_repeatable(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Ident(_) => true,
        ExprKind::Field(inner, _, _) | ExprKind::Unary(_, inner) => is_repeatable(inner),
        ExprKind::Binary(_, l, r) => is_repeatable(l) && is_repeatable(r),
        _ => false,
    }
}

/// Does the program declare an index method? Only then is a probe needed for `a[i]`.
pub(crate) fn declares_index(prog: &Program) -> bool {
    let suffixes = [INDEX, INDEX_REF, SET_INDEX].map(|m| format!("{}{}", impls::SEP, m));
    prog.funcs.iter().any(|f| suffixes.iter().any(|s| f.name.ends_with(s.as_str())))
}

pub(crate) fn is_intrinsic(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Call(name, _, _) if name == KEY_HASH || name == SCALAR_TYPE)
}

pub(crate) struct Typed<'a> {
    pub(crate) tcx: &'a TypeCtx,
    pub(crate) types: &'a [Type],
    pub(crate) fns: &'a crate::fntable::FnTable,
    pub(crate) next: &'a mut u32,
    pub(crate) rewritten: &'a mut usize,
    pub(crate) untyped: &'a mut usize,
    pub(crate) dg: &'a mut crate::diag::Diags,
}

/// The index methods of one struct type.
struct Methods {
    by_value: bool,
    by_ref: bool,
    set: bool,
}

impl Typed<'_> {
    fn ty(&self, e: &Expr) -> Option<Type> {
        match self.types.get(e.id as usize) {
            Some(Type::Error) | None => None,
            Some(t) => Some(t.clone()),
        }
    }

    fn has(&self, method: &str, t: &Type) -> bool {
        impls::target_of(self.tcx, self.fns, method, t).is_some()
    }

    fn index_methods(&mut self, base: &Expr) -> Option<Methods> {
        let Some(t) = self.ty(base) else {
            *self.untyped += 1;
            return None;
        };
        if !matches!(t, Type::Struct(_)) || crate::strtype::is_str_like(&t) {
            return None;
        }
        let found = Methods {
            by_value: self.has(INDEX, &t),
            by_ref: self.has(INDEX_REF, &t),
            set: self.has(SET_INDEX, &t),
        };
        (found.by_value || found.by_ref || found.set).then_some(found)
    }

    fn node(&mut self, span: Span, kind: ExprKind) -> Expr {
        let id = *self.next;
        *self.next += 1;
        Expr { id, kind, span }
    }

    fn method(&mut self, span: Span, name: &str, args: Vec<Expr>) -> Expr {
        self.node(span, ExprKind::Call(format!("{}{}", impls::P_CALL, name), args, span))
    }

    fn copy(&mut self, e: &Expr) -> Expr {
        let mut twin = e.clone();
        crate::mono::renumber_expr(&mut twin, self.next);
        twin
    }

    pub(crate) fn expr(&mut self, e: &mut Expr) {
        match &e.kind {
            ExprKind::Index(..) => self.index(e),
            ExprKind::Call(name, _, _) if name == SCALAR_TYPE => self.scalar_type(e),
            ExprKind::Call(name, _, _) if name == KEY_HASH => self.key_hash(e),
            _ => {}
        }
    }

    /// `a[i]` as a value or a place.
    fn index(&mut self, e: &mut Expr) {
        let ExprKind::Index(base, idx) = &e.kind else { return };
        let Some(methods) = self.index_methods(base) else { return };
        if !methods.by_ref && !methods.by_value {
            return;
        }
        let args = vec![(**base).clone(), (**idx).clone()];
        let span = e.span;
        if methods.by_ref {
            let call = self.method(span, INDEX_REF, args);
            PLACE_CALLS.with(|s| s.borrow_mut().insert(call.id));
            e.kind = ExprKind::Unary(UnOp::Deref, Box::new(call));
        } else {
            *e = self.method(span, INDEX, args);
        }
        *self.rewritten += 1;
    }

    /// Writes through an index, before the target is rewritten as a value.
    pub(crate) fn stmt(&mut self, s: &mut Stmt) {
        let replacement = match s {
            Stmt::Assign { target, value, span } => self.assign(target, value, *span),
            Stmt::AssignOp { target, op, value, span } => self.assign_op(target, *op, value, *span),
            Stmt::Step { target, up, span } => {
                let op = if *up { BinOp::Add } else { BinOp::Sub };
                let one = self.node(*span, ExprKind::Int(1));
                self.assign_op(target, op, &one, *span)
            }
            _ => None,
        };
        if let Some(new) = replacement {
            *s = new;
            *self.rewritten += 1;
        }
    }

    fn assign(&mut self, target: &Expr, value: &Expr, span: Span) -> Option<Stmt> {
        let ExprKind::Index(base, idx) = &target.kind else { return None };
        if !self.index_methods(base)?.set {
            return None;
        }
        let args = vec![(**base).clone(), (**idx).clone(), value.clone()];
        Some(Stmt::Expr(self.method(span, SET_INDEX, args)))
    }

    /// Without a place (`index_ref`): `a.set_index(i, a.index(i) op v)`, `i` once.
    fn assign_op(&mut self, target: &Expr, op: BinOp, value: &Expr, span: Span) -> Option<Stmt> {
        let ExprKind::Index(base, idx) = &target.kind else { return None };
        let methods = self.index_methods(base)?;
        if methods.by_ref || !methods.set || !methods.by_value {
            return None;
        }
        let (key, hold) = self.key_used_twice(base, idx, span)?;
        let read_base = self.copy(base);
        let read_key = self.copy(&key);
        let current = self.method(span, INDEX, vec![read_base, read_key]);
        let combined = self.node(span, ExprKind::Binary(op, Box::new(current), Box::new(value.clone())));
        let store = Stmt::Expr(self.method(span, SET_INDEX, vec![(**base).clone(), key, combined]));
        match hold {
            None => Some(store),
            Some(hold) => Some(Stmt::Block(Block { stmts: vec![hold, store], span, end: span })),
        }
    }

    /// The key of `a[i] op= v` is read and written, but evaluated once: a key
    /// with a call is held in a local of the parameter type.
    fn key_used_twice(&mut self, base: &Expr, idx: &Expr, span: Span) -> Option<(Expr, Option<Stmt>)> {
        if is_repeatable(idx) {
            return Some((idx.clone(), None));
        }
        let t = self.ty(base)?;
        let (full, _) = impls::target_of(self.tcx, self.fns, INDEX, &t)?;
        let param = self.fns.get(&full)?.params.get(1)?.clone();
        let name = format!("__ix{}", idx.id);
        let ty = Some(generated_type(&self.tcx.name_of(&param)));
        let hold = Stmt::Let { name: name.clone(), mutable: false, ty, init: idx.clone(), span };
        Some((self.node(span, ExprKind::Ident(name)), Some(hold)))
    }

    /// `true` for the types whose zero is a value and whose comparison is cheap.
    fn scalar_type(&mut self, e: &mut Expr) {
        let ExprKind::Call(_, args, _) = &e.kind else { return };
        let Some(t) = args.first().and_then(|a| self.ty(a)) else { return };
        let scalar = t.is_concrete_int() || t.is_float() || t == Type::Bool || t.is_ptr() || t.is_fn();
        e.kind = ExprKind::Bool(scalar);
        *self.rewritten += 1;
    }

    fn key_hash(&mut self, e: &mut Expr) {
        let ExprKind::Call(_, args, _) = &e.kind else { return };
        let Some(key) = args.first().cloned() else { return };
        let Some(t) = self.ty(&key) else { return };
        let span = e.span;
        *e = match self.hash_of(key, &t, span) {
            Some(hash) => hash,
            None => {
                let shown = self.tcx.name_of(&t);
                self.dg.error_note(
                    span,
                    format!("a 'Map' or 'Set' key needs eq and hash, '{}' has none", shown),
                    "add #[derive(Eq, Hash)] to the type",
                );
                self.node(span, ExprKind::Int(0))
            }
        };
        *self.rewritten += 1;
    }

    fn hash_of(&mut self, key: Expr, t: &Type, span: Span) -> Option<Expr> {
        if t.is_concrete_int() || *t == Type::Bool || t.is_ptr() || t.is_fn() {
            let to = generated_type("u64");
            return Some(self.node(span, ExprKind::Cast(Box::new(key), to)));
        }
        if crate::strtype::is_str_like(t) {
            return Some(self.hash_str(key, span));
        }
        if let Some((_, fields)) = crate::value_eq::tuple_fields(self.tcx, t) {
            return self.hash_tuple(key, fields, span);
        }
        (self.has("hash", t) && self.has("eq", t)).then(|| self.method(span, "hash", vec![key]))
    }

    fn hash_str(&mut self, key: Expr, span: Span) -> Expr {
        let twin = self.copy(&key);
        let data = self.node(span, ExprKind::Field(Box::new(key), "p".to_string(), span));
        let data = self.node(span, ExprKind::Cast(Box::new(data), generated_type("u64")));
        let len = self.node(span, ExprKind::Field(Box::new(twin), "n".to_string(), span));
        self.node(span, ExprKind::Call(HASH_BYTES.to_string(), vec![data, len], span))
    }

    /// The element hashes, combined in order; each is resolved in a later round.
    fn hash_tuple(&mut self, key: Expr, fields: Vec<(String, Type)>, span: Span) -> Option<Expr> {
        let mut hash: Option<Expr> = None;
        for (field, _) in fields {
            let base = self.copy(&key);
            let element = self.node(span, ExprKind::Field(Box::new(base), field, span));
            let next = self.node(span, ExprKind::Call(KEY_HASH.to_string(), vec![element], span));
            hash = Some(match hash {
                None => next,
                Some(so_far) => {
                    let mix = self.node(span, ExprKind::Int(TUPLE_MIX));
                    let to = generated_type("u64");
                    let mix = self.node(span, ExprKind::Cast(Box::new(mix), to));
                    let spread = self.node(span, ExprKind::Binary(BinOp::MulWrap, Box::new(so_far), Box::new(mix)));
                    self.node(span, ExprKind::Binary(BinOp::Xor, Box::new(spread), Box::new(next)))
                }
            });
        }
        hash
    }
}
