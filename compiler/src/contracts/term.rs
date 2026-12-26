// SPDX-License-Identifier: MPL-2.0
//! Expressions as linear terms over named values. Arithmetic is read as
//! mathematical arithmetic, which is only right where it traps on overflow:
//! in `#[unchecked]` bodies and for the `+%`/`+|` forms the result is unknown.

use crate::ast::{BinOp, Expr, ExprKind, UnOp};
use crate::fx::{HashMap, HashSet};
use crate::sema::TypeInfo;
use crate::types::Type;

use super::desugar::strip_deref;
use super::env::{Atoms, Env};
use super::linear::Lin;
use super::text;

/// A vector cannot hold more elements than the address space has bytes.
const MAX_LEN: i128 = i64::MAX as i128;

pub(super) fn type_range(t: &Type) -> Option<(i128, i128)> {
    Some(match t {
        Type::I8 => (i8::MIN as i128, i8::MAX as i128),
        Type::I16 => (i16::MIN as i128, i16::MAX as i128),
        Type::I32 => (i32::MIN as i128, i32::MAX as i128),
        Type::I64 | Type::Isize => (i64::MIN as i128, i64::MAX as i128),
        Type::U8 => (0, u8::MAX as i128),
        Type::U16 => (0, u16::MAX as i128),
        Type::U32 => (0, u32::MAX as i128),
        Type::U64 | Type::Usize => (0, u64::MAX as i128),
        _ => return None,
    })
}

/// How the callee's names read at a call: parameters stand for the caller's
/// argument expressions, `result` for the value the call was bound to.
#[derive(Default)]
pub(super) struct Binding<'a> {
    pub args: HashMap<String, &'a Expr>,
    pub result: Option<Lin>,
}

/// What the translation needs to know about the function it is in.
pub(super) struct Scope<'a> {
    pub info: &'a TypeInfo,
    pub locals: HashSet<String>,
    /// Locals that can change without being assigned by name.
    pub aliased: HashSet<String>,
    pub unchecked: bool,
}

impl Scope<'_> {
    pub fn ty(&self, e: &Expr) -> Type {
        self.info.expr_types.get(e.id as usize).cloned().unwrap_or(Type::Error)
    }

    /// `a.b.c` and the root name, for a place reached through fields.
    fn path(&self, e: &Expr, b: &Binding) -> Option<(String, String)> {
        match &strip_deref(e).kind {
            ExprKind::Ident(n) => match b.args.get(n) {
                Some(arg) => self.path(arg, &Binding::default()),
                None => self.locals.contains(n).then(|| (n.clone(), n.clone())),
            },
            ExprKind::Field(base, f, _) => {
                self.path(base, b).map(|(root, p)| (root, format!("{p}.{f}")))
            }
            _ => None,
        }
    }

    fn atom(&self, env: &Env, atoms: &mut Atoms, root: &str, path: &str, through_memory: bool, range: (i128, i128)) -> Lin {
        let mut key = format!("{path}@{}", env.version_of(root));
        if through_memory || self.aliased.contains(root) {
            key.push_str(&format!("#{}", env.epoch));
        }
        Lin::atom(atoms.intern(key, path, range))
    }

    /// The length of a vector, text or array named by a path.
    pub fn len_of(&self, env: &Env, atoms: &mut Atoms, base: &Expr, b: &Binding) -> Option<Lin> {
        let t = match self.ty(base) {
            Type::Ptr { inner, .. } => *inner,
            t => t,
        };
        if let Type::Array(_, n) = t {
            return Some(Lin::constant(n as i128));
        }
        crate::foreach::seq_struct(&self.info.tcx, &t)?;
        let (root, path) = self.path(base, b)?;
        Some(self.atom(env, atoms, &root, &format!("{path}.len()"), true, (0, MAX_LEN)))
    }

    /// The value of an integer expression; `None` for anything else.
    pub fn term(&self, env: &Env, atoms: &mut Atoms, e: &Expr, b: &Binding) -> Option<Lin> {
        if let ExprKind::Int(n) = e.kind {
            return Some(Lin::constant(n));
        }
        let range = type_range(&self.ty(e))?;
        let known = self.structural(env, atoms, e, b, range);
        Some(known.unwrap_or_else(|| atoms.unknown(&text::show(e), range)))
    }

    fn structural(&self, env: &Env, atoms: &mut Atoms, e: &Expr, b: &Binding, range: (i128, i128)) -> Option<Lin> {
        match &e.kind {
            ExprKind::Ident(n) if n == super::RESULT && b.result.is_some() => b.result.clone(),
            ExprKind::Ident(n) => match b.args.get(n) {
                Some(arg) => self.term(env, atoms, arg, &Binding::default()),
                None if self.locals.contains(n) => Some(self.atom(env, atoms, n, n, false, range)),
                None => self.info.consts.get(n).map(|(_, v)| Lin::constant(*v)),
            },
            ExprKind::Field(..) | ExprKind::Unary(UnOp::Deref, _) => {
                let (root, path) = self.path(e, b)?;
                Some(self.atom(env, atoms, &root, &path, true, range))
            }
            ExprKind::Call(n, args, _) if n == "method len" && args.len() == 1 => self.len_of(env, atoms, &args[0], b),
            ExprKind::Cast(a, _) => {
                let from = type_range(&self.ty(a))?;
                // A narrowing cast either traps or wraps depending on the level.
                (range.0 <= from.0 && from.1 <= range.1).then(|| self.term(env, atoms, a, b))?
            }
            ExprKind::Unary(UnOp::Neg, a) if !self.unchecked => {
                Lin::default().add_scaled(&self.term(env, atoms, a, b)?, -1)
            }
            ExprKind::Binary(op, l, r) if !self.unchecked => {
                let (l, r) = (self.term(env, atoms, l, b)?, self.term(env, atoms, r, b)?);
                self.arithmetic(env, atoms, *op, l, r, range)
            }
            _ => None,
        }
    }

    fn arithmetic(&self, env: &Env, atoms: &mut Atoms, op: BinOp, l: Lin, r: Lin, range: (i128, i128)) -> Option<Lin> {
        match op {
            BinOp::Add => l.add_scaled(&r, 1),
            BinOp::Sub => l.add_scaled(&r, -1),
            BinOp::Mul => match (l.as_constant(), r.as_constant()) {
                (Some(k), _) => Lin::default().add_scaled(&r, k),
                (_, Some(k)) => Lin::default().add_scaled(&l, k),
                _ => None,
            },
            // A non-negative value modulo a positive constant stays below it.
            BinOp::Rem => {
                let k = r.as_constant().filter(|k| *k > 0)?;
                let non_negative = atoms.entails(env, &Lin::default().add_scaled(&l, -1)?);
                non_negative.then(|| atoms.unknown("remainder", (0, (k - 1).min(range.1))))
            }
            // A non-negative value shifted or divided by a constant only shrinks.
            BinOp::Shr | BinOp::Div => {
                let k = r.as_constant().filter(|k| *k > 0 && *k < 64)?;
                let non_negative = atoms.entails(env, &Lin::default().add_scaled(&l, -1)?);
                let top = if op == BinOp::Shr { range.1 >> k } else { range.1 / k };
                non_negative.then(|| atoms.unknown("quotient", (0, top)))
            }
            // `x & mask` with a constant mask lies within it.
            BinOp::And => {
                let mask = r.as_constant().or(l.as_constant()).filter(|m| *m >= 0)?;
                Some(atoms.unknown("masked", (0, mask)))
            }
            _ => None,
        }
    }
}
