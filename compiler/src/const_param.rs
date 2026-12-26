// SPDX-License-Identifier: MPL-2.0
//! Constant parameters: `struct Ring[T, const N: usize]`, `fn total[const N: usize](a: &[T; N])`.
//!
//! A constant argument travels with the type arguments as the name made of its digits
//! (`Ring__i32__4`): no source type starts with a digit. Inside a template an array
//! length `N` is a reserved code until monomorphization puts the number in, and `N` in
//! an expression becomes the number.

use std::cell::RefCell;

use crate::ast::{Expr, ExprKind, TypeExpr};
use crate::diag::{Diags, Span};
use crate::fx::HashMap;
use crate::lexer::TokKind;
use crate::parser::Parser;
use crate::sema_generic::TyParam;

/// Array lengths from here on stand for a parameter; no real array is this long.
const LEN_PARAM: u64 = 1 << 62;
const TYPE_OF_VALUE: &str = "usize";

thread_local! {
    static LENGTHS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn reset() {
    LENGTHS.with(|l| l.borrow_mut().clear());
}

/// The number a type argument stands for, `None` for a type.
pub(crate) fn value_of(te: &TypeExpr) -> Option<u64> {
    match te {
        TypeExpr::Named(n, _) => n.parse().ok(),
        _ => None,
    }
}

pub(crate) fn value_arg(v: u64, at: Span) -> TypeExpr {
    TypeExpr::Named(v.to_string(), at)
}

/// The length code of the parameter `name`.
pub(crate) fn length_code(name: &str) -> u64 {
    LENGTHS.with(|l| {
        let mut names = l.borrow_mut();
        let at = names.iter().position(|n| n == name).unwrap_or_else(|| {
            names.push(name.to_string());
            names.len() - 1
        });
        LEN_PARAM + at as u64
    })
}

/// `[T; N]` in a template with the parameter `N` (which hides a constant of that name).
pub(crate) fn template_length(e: &Expr) -> Option<u64> {
    match &e.kind {
        ExprKind::Ident(n) if crate::sema_generic::is_open_param(n) => Some(length_code(n)),
        _ => None,
    }
}

/// (strong, weak) type of `[a, b, c]` / `[v; 3]`: the length is evident, the element type
/// is as sure as that of the first element.
pub(crate) fn array_ty(
    array: &Expr,
    elem_ty: impl Fn(&Expr) -> (Option<TypeExpr>, Option<TypeExpr>),
) -> (Option<TypeExpr>, Option<TypeExpr>) {
    let (first, len) = match &array.kind {
        ExprKind::ArrayLit(els) => (els.first(), Some(els.len() as u64)),
        ExprKind::ArrayRepeat(v, n) => (Some(&**v), crate::arraylen::eval(n.span.file, n).ok()),
        _ => (None, None),
    };
    let (Some(first), Some(len)) = (first, len) else {
        return (None, None);
    };
    let span = array.span;
    let wrap = |elem: TypeExpr| TypeExpr::Array { elem: Box::new(elem), len, span };
    let (strong, weak) = elem_ty(first);
    (strong.map(wrap), weak.map(wrap))
}

/// The same for `&[..]`: a reference to that array.
pub(crate) fn reference_ty(found: (Option<TypeExpr>, Option<TypeExpr>), span: Span) -> (Option<TypeExpr>, Option<TypeExpr>) {
    let wrap = |t: TypeExpr| TypeExpr::Ptr { mutable: false, reference: true, inner: Box::new(t), span };
    (found.0.map(wrap), found.1.map(wrap))
}

/// The parameter behind an array length, `None` for a number.
pub(crate) fn length_param(len: u64) -> Option<String> {
    let at = len.checked_sub(LEN_PARAM)?;
    LENGTHS.with(|l| l.borrow().get(usize::try_from(at).ok()?).cloned())
}

/// A length after the parameters of `map` are bound.
pub(crate) fn bind_length(len: u64, map: &HashMap<String, TypeExpr>) -> u64 {
    length_param(len).and_then(|name| map.get(&name).and_then(value_of)).unwrap_or(len)
}

/// `N` as a value in a template body: the number, typed like the parameter.
pub(crate) fn bind_value(e: &mut Expr, v: u64) {
    let number = Expr { kind: ExprKind::Int(v.into()), span: e.span, id: e.id };
    e.kind = ExprKind::Cast(Box::new(number), TypeExpr::Named(TYPE_OF_VALUE.to_string(), e.span));
}

/// Does the type argument fit the kind of the parameter? Reports if not.
pub(crate) fn check_kind(dg: &mut Diags, param: &TyParam, arg: &TypeExpr, base: &str, at: Span) -> bool {
    let wanted = match (param.is_const, value_of(arg)) {
        (true, None) if !is_param_name(arg) => "a constant parameter: write a constant",
        (false, Some(_)) => "a type parameter: write a type",
        _ => return true,
    };
    dg.error(at, format!("'{}' of '{}' is {}", param.name, base, wanted));
    false
}

fn is_param_name(arg: &TypeExpr) -> bool {
    matches!(arg, TypeExpr::Named(n, _) if LENGTHS.with(|l| l.borrow().contains(n)))
}

impl Parser<'_> {
    /// The rest of `const N: usize` in a parameter list.
    pub(crate) fn const_param(&mut self) -> Option<TyParam> {
        let (name, _) = self.ident("after 'const' in a parameter list")?;
        if !self.expect(TokKind::Colon, "after the name of a constant parameter") {
            return None;
        }
        let (ty, at) = self.ident("for the type of a constant parameter")?;
        if ty != TYPE_OF_VALUE {
            self.dg.error(at, format!("a constant parameter has the type '{}'", TYPE_OF_VALUE));
        }
        length_code(&name);
        Some(TyParam { name, bounds: Vec::new(), is_const: true })
    }

    /// One argument of `Name[..]`: a constant expression or a type.
    pub(crate) fn generic_arg(&mut self) -> Option<TypeExpr> {
        if !self.at_constant() {
            return self.parse_type();
        }
        let e = self.expr();
        match crate::arraylen::eval(self.file, &e) {
            Ok(v) => Some(value_arg(v, e.span)),
            Err(msg) => {
                self.dg.error(e.span, format!("expected a constant argument: {}", msg));
                Some(value_arg(0, e.span))
            }
        }
    }

    /// A number, or the name of a constant (`SIZE`, `geo.SIZE`).
    fn at_constant(&self) -> bool {
        let tok = |i: usize| self.toks.get(self.pos + i).map(|t| &t.kind);
        match tok(0) {
            Some(TokKind::Int(_)) => true,
            Some(TokKind::Ident(first)) => match (tok(1), tok(2)) {
                (Some(TokKind::Dot), Some(TokKind::Ident(name))) => {
                    crate::arraylen::names_constant(self.file, Some(first), name)
                }
                _ => crate::arraylen::names_constant(self.file, None, first),
            },
            _ => false,
        }
    }
}
