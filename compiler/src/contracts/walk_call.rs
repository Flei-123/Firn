// SPDX-License-Identifier: MPL-2.0
//! Expressions: what has to hold to evaluate them (bounds, arithmetic,
//! contracts) and what they change. Code the walk does not look into
//! (`match`, closures) changes everything and proves nothing.

use crate::ast::{BinOp, Block, Expr, ExprKind, Program, Stmt, UnOp};
use crate::diag::Span;
use crate::types::Type;

use super::env::Env;
use super::linear::Lin;
use super::purity::READING_METHODS;
use super::term::{type_range, Binding};
use super::text;
use super::walk::{callee_of, each_expr, Outcome, Walker};
use super::CHECK;

enum Effect {
    None,
    Writes,
    /// Hidden code: may also assign any local.
    Hidden,
}

impl Walker<'_> {
    fn effect_of(&self, e: &Expr) -> Effect {
        let ExprKind::Call(n, args, _) = &e.kind else {
            return match e.kind {
                ExprKind::Lambda(_) => Effect::Hidden,
                ExprKind::Syscall(_) => Effect::Writes,
                _ => Effect::None,
            };
        };
        if n.starts_with("__match") {
            return Effect::Hidden;
        }
        let reads = READING_METHODS.contains(&n.as_str())
            && args.first().is_some_and(|r| crate::foreach::seq_struct(&self.scope.info.tcx, &self.scope.ty(r)).is_some()
                || matches!(self.scope.ty(r), Type::Array(..)));
        if reads || n == CHECK || callee_of(self.scope.info, e).is_some_and(|c| self.table.pure.contains(&c)) {
            return Effect::None;
        }
        Effect::Writes
    }

    pub fn expr_has_effects(&self, e: &Expr) -> bool {
        let mut any = !matches!(self.effect_of(e), Effect::None);
        crate::ast::walk::children(e, &mut |c| any |= self.expr_has_effects(c));
        any
    }

    /// May the block change anything reachable through memory?
    pub fn has_effects(&self, b: &Block) -> bool {
        let mut any = false;
        each_expr(b, &mut |e| any |= !matches!(self.effect_of(e), Effect::None));
        any || self.writes_through_place(b)
    }

    /// A store through a field, pointer or non-integer element in the block.
    fn writes_through_place(&self, b: &Block) -> bool {
        b.stmts.iter().any(|s| {
            let here = match s {
                Stmt::Assign { target, .. } | Stmt::AssignOp { target, .. } | Stmt::Step { target, .. } => {
                    match &target.kind {
                        ExprKind::Field(..) | ExprKind::Unary(UnOp::Deref, _) => true,
                        ExprKind::Index(base, _) => !self.keeps_lengths(target, base),
                        _ => false,
                    }
                }
                Stmt::If { els: Some(e), .. } => {
                    self.writes_through_place(&Block { stmts: vec![(**e).clone()], span: b.span, end: b.end })
                }
                _ => false,
            };
            let mut inner = false;
            super::walk::stmt_parts(s, &mut |part| {
                if let super::walk::Part::Block(blk) = part {
                    inner |= self.writes_through_place(blk);
                }
            });
            here || inner
        })
    }

    /// An integer element of an array or vector holds no length and no field.
    pub fn keeps_lengths(&self, element: &Expr, base: &Expr) -> bool {
        let base = match self.scope.ty(base) {
            Type::Ptr { inner, .. } if matches!(*inner, Type::Array(..) | Type::Struct(_)) => *inner,
            t => t,
        };
        let sequence = matches!(base, Type::Array(..)) || crate::foreach::seq_struct(&self.scope.info.tcx, &base).is_some();
        sequence && self.scope.ty(element).is_int()
    }

    pub fn indexed_length(&mut self, env: &Env, base: &Expr) -> Option<Lin> {
        self.scope.len_of(env, &mut self.atoms, base, &Binding::default())
    }

    pub fn expr(&mut self, env: &mut Env, e: &Expr) {
        match &e.kind {
            ExprKind::Binary(op @ (BinOp::LAnd | BinOp::LOr), l, r) => {
                self.expr(env, l);
                let mut right = env.clone();
                self.assume_tested(&mut right, l, *op == BinOp::LAnd);
                self.expr(&mut right, r);
                let other = env.clone();
                env.join(&right, &other, &mut self.atoms);
                return;
            }
            ExprKind::IfElse(c, a, b) => {
                self.expr(env, c);
                let (mut yes, mut no) = (env.clone(), env.clone());
                self.assume_tested(&mut yes, c, true);
                self.assume_tested(&mut no, c, false);
                self.expr(&mut yes, a);
                self.expr(&mut no, b);
                env.join(&yes, &no, &mut self.atoms);
                return;
            }
            ExprKind::Call(n, args, _) if n == CHECK => {
                if let Some(c) = args.first() {
                    self.ensure_here(env, e, c);
                }
                return;
            }
            _ => {}
        }
        crate::ast::walk::children(e, &mut |c| self.expr(env, c));
        match &e.kind {
            ExprKind::Index(base, idx) => self.index(env, e, base, idx),
            ExprKind::Binary(op, l, r) => self.arithmetic(env, e, *op, l, r),
            ExprKind::Cast(a, _) => self.cast(env, e, a),
            ExprKind::Unary(UnOp::Neg, a) => {
                let v = self.scope.term(env, &mut self.atoms, a, &Binding::default());
                let neg = v.and_then(|v| Lin::default().add_scaled(&v, -1));
                self.in_range(env, e, neg);
            }
            ExprKind::Call(n, args, span) => self.call(env, e, n, args, *span),
            _ => {}
        }
        match self.effect_of(e) {
            Effect::None => {}
            Effect::Writes => env.memory_written(&mut self.atoms),
            Effect::Hidden => {
                env.havoc(&self.scope.locals, &mut self.atoms);
                self.open(e.span, "what a 'match' or closure does", "nothing is looked into");
            }
        }
    }

    fn index(&mut self, env: &mut Env, e: &Expr, base: &Expr, idx: &Expr) {
        if self.expr_has_effects(e) {
            return self.open(e.span, "an index with side effects", "nothing");
        }
        let Some(len) = self.indexed_length(env, base) else {
            if !matches!(self.scope.ty(base), Type::Ptr { .. }) {
                self.open(e.span, "that this index is in bounds", "nothing");
            }
            return;
        };
        let Some(i) = self.scope.term(env, &mut self.atoms, idx, &Binding::default()) else { return };
        let below = i.add_scaled(&len, -1).and_then(|l| l.add_scaled(&Lin::constant(1), 1));
        let non_negative = Lin::default().add_scaled(&i, -1);
        let proven = [&below, &non_negative].iter().all(|g| g.as_ref().is_some_and(|g| self.atoms.entails(env, g)));
        if proven {
            self.out.proven.insert(e.id);
            return;
        }
        let known = self.atoms.describe(env, &[i.clone(), len]);
        self.open(e.span, &format!("that '{}' is in bounds", text::show(e)), &known);
    }

    /// Does `value` fit the type of `e`? If so the check of `e` can go.
    fn in_range(&mut self, env: &Env, e: &Expr, value: Option<Lin>) {
        let Some((lo, hi)) = type_range(&self.scope.ty(e)) else { return };
        let fits = value.as_ref().is_some_and(|v| {
            let low = Lin::constant(lo).add_scaled(v, -1);
            let high = v.add_scaled(&Lin::constant(hi), -1);
            [low, high].into_iter().all(|g| g.is_some_and(|g| self.atoms.entails(env, &g)))
        });
        if fits {
            self.out.proven.insert(e.id);
        } else {
            let known = self.atoms.describe(env, &value.into_iter().collect::<Vec<_>>());
            self.open(e.span, &format!("that '{}' does not overflow", text::show(e)), &known);
        }
    }

    fn non_zero(&mut self, env: &mut Env, e: &Expr, divisor: &Expr) {
        let Some(d) = self.scope.term(env, &mut self.atoms, divisor, &Binding::default()) else { return };
        // Positive is enough; a negative divisor would need the MIN case too.
        let positive = Lin::constant(1).add_scaled(&d, -1);
        if !positive.is_some_and(|g| self.atoms.entails(env, &g)) {
            let known = self.atoms.describe(env, &[d]);
            self.open(e.span, &format!("that '{}' divides by a positive value", text::show(e)), &known);
        }
    }

    fn arithmetic(&mut self, env: &mut Env, e: &Expr, op: BinOp, l: &Expr, r: &Expr) {
        if !self.no_panic || !self.scope.ty(e).is_int() {
            return;
        }
        if self.expr_has_effects(e) {
            return self.open(e.span, "arithmetic on operands with side effects", "nothing");
        }
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let l = self.scope.term(env, &mut self.atoms, l, &Binding::default());
                let r = self.scope.term(env, &mut self.atoms, r, &Binding::default());
                let value = self.combine(op, l, r);
                self.in_range(env, e, value);
            }
            BinOp::Div | BinOp::Rem => self.non_zero(env, e, r),
            BinOp::Shl | BinOp::Shr => {
                let bits = self.scope.ty(e).bits() as i128;
                let amount = self.scope.term(env, &mut self.atoms, r, &Binding::default());
                let ok = amount.and_then(|a| a.add_scaled(&Lin::constant(bits - 1), -1));
                if !ok.is_some_and(|g| self.atoms.entails(env, &g)) {
                    self.open(e.span, &format!("that the shift in '{}' is in range", text::show(e)), "nothing");
                }
            }
            _ => {}
        }
    }

    fn combine(&mut self, op: BinOp, l: Option<Lin>, r: Option<Lin>) -> Option<Lin> {
        let (l, r) = (l?, r?);
        match op {
            BinOp::Add => l.add_scaled(&r, 1),
            BinOp::Sub => l.add_scaled(&r, -1),
            BinOp::Mul => match (l.as_constant(), r.as_constant()) {
                (Some(k), _) => Lin::default().add_scaled(&r, k),
                (_, Some(k)) => Lin::default().add_scaled(&l, k),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value `target op= step` stores; checked like the plain operator.
    pub fn arithmetic_result(&mut self, env: &Env, target: &Expr, op: BinOp, old: Option<Lin>, step: Option<Lin>, span: Span) -> Option<Lin> {
        if self.scope.unchecked {
            return None;
        }
        let value = self.combine(op, old, step);
        if self.no_panic && self.scope.ty(target).is_int() {
            let range = type_range(&self.scope.ty(target));
            let fits = value.as_ref().zip(range).is_some_and(|(v, (lo, hi))| {
                let low = Lin::constant(lo).add_scaled(v, -1);
                let high = v.add_scaled(&Lin::constant(hi), -1);
                [low, high].into_iter().all(|g| g.is_some_and(|g| self.atoms.entails(env, &g)))
            });
            if !fits {
                let known = self.atoms.describe(env, &value.clone().into_iter().collect::<Vec<_>>());
                self.open(span, &format!("that '{}' does not overflow", text::show(target)), &known);
            }
        }
        value
    }

    fn cast(&mut self, env: &mut Env, e: &Expr, from: &Expr) {
        let (Some(to), Some(src)) = (type_range(&self.scope.ty(e)), type_range(&self.scope.ty(from))) else { return };
        if !self.no_panic || (to.0 <= src.0 && src.1 <= to.1) {
            return;
        }
        let v = self.scope.term(env, &mut self.atoms, from, &Binding::default());
        self.in_range(env, e, v);
    }

    /// A check the desugaring placed in this body.
    fn ensure_here(&mut self, env: &mut Env, check: &Expr, cond: &Expr) {
        if self.cond().prove(env, cond, true, &Binding::default()) {
            self.out.proven.insert(cond.id);
        } else {
            let known = self.cond().known(env, cond, &Binding::default());
            self.open(check.span, &format!("'{}'", text::show(cond)), &known);
        }
        self.cond().assume(env, cond, true, &Binding::default());
    }

    fn call(&mut self, env: &mut Env, e: &Expr, name: &str, args: &[Expr], span: Span) {
        let table = self.table;
        let callee = callee_of(self.scope.info, e).unwrap_or_else(|| name.to_string());
        let Some(contract) = table.contracts.get(&callee) else {
            self.plain_call(e, name, &callee);
            return;
        };
        let binding = Binding { args: contract.params.iter().cloned().zip(args.iter()).collect(), result: None };
        let mut open = false;
        // An argument that changes something may leave another one outdated.
        let stable = !args.iter().any(|a| self.expr_has_effects(a));
        for cond in &contract.requires {
            if stable && self.cond().prove(env, cond, true, &binding) {
                continue;
            }
            open = true;
            let shown = text::show(cond);
            let known = self.cond().known(env, cond, &binding);
            if stable && self.cond().prove(env, cond, false, &binding) {
                let at = format!("{}:{}", cond.span.line, cond.span.col);
                self.dg.error(
                    span,
                    format!("this call breaks 'requires {shown}' of '{callee}' (declared at {at}); known here: {known}"),
                );
            } else {
                self.open(span, &format!("'requires {shown}' of '{callee}'"), &known);
            }
        }
        if !open {
            // The suffix is added to the spelling, so `x.m()` stays a method call.
            let entry = format!("{name}{}", &contract.unchecked_entry[callee.len()..]);
            self.out.redirect.insert(e.id, entry);
        }
        let safe = table.no_panic.contains(&format!("{callee}__impl")) || table.no_panic.contains(&callee);
        if !safe {
            self.open(span, &format!("that '{callee}' cannot panic"), "it is not marked #[no_panic]");
        }
    }

    fn plain_call(&mut self, e: &Expr, name: &str, callee: &str) {
        let builtin = READING_METHODS.contains(&name) || name.starts_with("__match");
        if !builtin && !self.table.no_panic.contains(callee) {
            self.open(e.span, &format!("that '{callee}' cannot panic"), "it is not marked #[no_panic]");
        }
    }

    /// `let x = f(..)`: the `ensures` of `f` hold for `x`.
    pub fn learn_result(&mut self, env: &mut Env, name: &str, init: &Expr) {
        let ExprKind::Call(_, args, _) = &init.kind else { return };
        let table = self.table;
        let Some(callee) = callee_of(self.scope.info, init) else { return };
        let Some(contract) = table.contracts.get(&callee) else { return };
        let place = Expr { id: init.id, span: init.span, kind: ExprKind::Ident(name.to_string()) };
        let result = self.scope.term(env, &mut self.atoms, &place, &Binding::default());
        // A parameter stands for the argument's value after the call, which
        // is only the same if the argument is not the name just bound.
        let shadowed = args.iter().any(|a| super::walk::root_name(a).as_deref() == Some(name));
        if shadowed || args.iter().any(|a| self.expr_has_effects(a) || matches!(a.kind, ExprKind::Unary(UnOp::InoutOf, _))) {
            return;
        }
        let binding = Binding { args: contract.params.iter().cloned().zip(args.iter()).collect(), result };
        for cond in &contract.ensures {
            if !text::show(cond).contains("__old") {
                self.cond().assume(env, cond, true, &binding);
            }
        }
    }
}

/// Rewrites the proven calls, and gives every open one an entry of its own
/// whose message names the caller.
pub(super) fn redirect(prog: &mut Program, out: &Outcome) {
    if out.redirect.is_empty() {
        return;
    }
    fn expr(e: &mut Expr, to: &crate::fx::HashMap<u32, String>) {
        if let (Some(name), ExprKind::Call(n, _, _)) = (to.get(&e.id), &mut e.kind) {
            *n = name.clone();
        }
        crate::ast::walk::children_mut(e, &mut |c| expr(c, to));
    }
    for f in prog.funcs.iter_mut() {
        crate::ast::walk::each_in_block(&mut f.body, &mut |e| expr(e, &out.redirect));
    }
}
