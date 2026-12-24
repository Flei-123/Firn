// SPDX-License-Identifier: MPL-2.0
//! **ROUND OWN-1 -- the move checker** (SPEC 3.3, ROADMAP r18).
//!
//! A type is *non-trivial* when destroying a value of it means running code:
//! a struct with `fn drop(inout self)` in its `impl`, or a struct / array that
//! contains such a value. Every other type is trivial and is simply copied --
//! this pass never looks at it. A program without a single `drop` is not
//! touched at all.
//!
//! A non-trivial value has exactly one owner. These uses *move* it:
//!
//! * `let y = x`, `y = x`, `return x`
//! * `f(x)` -- a call argument, also the receiver of a method that takes
//!   `self` by value
//! * a struct field or an array element in a literal
//!
//! After a move the name is dead: reading it, taking `&x` / `inout x` or
//! moving it again is an error ("use of moved value"). Assigning a new value
//! (`x = fresh()`) revives it.
//!
//! The rules are deliberately conservative, as SPEC 3.3 asks ("conditional
//! moves are rejected conservatively instead of being quietly given a
//! run-time flag"):
//!
//! * a value moved in one branch of an `if` but not in the other (or not
//!   leaving through `return`/`break`/`continue`) is an error;
//! * a value declared outside a loop cannot be moved inside it, unless the
//!   same statement gives it a new value (`x = f(x)`);
//! * no partial moves: a field, an array element or `*p` of a non-trivial
//!   type cannot be moved out of its owner;
//! * a move inside `defer` is not supported yet.
//!
//! The pass also checks the shape of `drop`: `fn drop(inout self)`, no result.
//!
//! The result for the lowering (ROUND OWN-2, `lower.rs`): the set of
//! identifier expressions that move a variable, and per `if` which branches
//! leave. With them the lowering knows at every exit which locals still own
//! a value and calls their `drop` in reverse order of declaration.

use crate::fx::{HashMap, HashSet};

use crate::ast::*;
use crate::diag::Span;
use crate::sema::{Checker, FnSig};
use crate::types::{Type, TypeCtx};

/// `// HOOK moves` in `sema::Checker::run`.
pub(crate) fn hook_check(ck: &mut Checker, prog: &Program) {
    let drops = drop_types(&ck.tcx, &ck.fns);
    // 1. the shape of every `drop`
    for f in &prog.funcs {
        if let Some(prefix) = f.name.strip_suffix("__drop") {
            let idx = match ck.tcx.by_name.get(prefix) {
                Some(i) => *i,
                None => continue,
            };
            let ok = match ck.fns.get(&f.name) {
                Some(FnSig { params, ret }) => {
                    *ret == Type::Void
                        && params.len() == 1
                        && matches!(&params[0], Type::Ptr { mutable: true, inner }
                            if matches!(**inner, Type::Struct(i) if i == idx))
                }
                None => true,
            };
            if !ok {
                ck.dg.error_note(
                    f.span,
                    format!("'drop' of '{}' has the wrong shape", prefix),
                    "a destructor is written 'fn drop(inout self)' and returns nothing",
                );
            }
        }
    }
    if drops.is_empty() && !crate::moveonly::enabled() {
        return;
    }
    // 2. the moves
    let mut errors: Vec<(Span, String, String)> = Vec::new();
    let mut moved: HashSet<ExprId> = HashSet::default();
    let mut consumed: HashSet<ExprId> = HashSet::default();
    let mut if_leaves: HashMap<ExprId, (bool, bool)> = HashMap::default();
    for f in &prog.funcs {
        if f.extern_info.is_some() || crate::moveonly::takes_bits(&f.name) {
            continue;
        }
        let sig = ck.fns.get(&f.name);
        let mut w = Walk {
            tcx: &ck.tcx,
            fns: &ck.fns,
            tys: &ck.expr_types,
            drops: &drops,
            vars: Vec::new(),
            loop_depth: 0,
            cond_depth: 0,
            in_defer: 0,
            renewed: None,
            errors: &mut errors,
            moved: &mut moved,
            consumed: &mut consumed,
            if_leaves: &mut if_leaves,
        };
        for (i, p) in f.params.iter().enumerate() {
            let nt = sig
                .and_then(|s| s.params.get(i))
                .map(|t| w.nontrivial(t))
                .unwrap_or(false);
            w.declare(&p.name, nt);
        }
        w.block(&f.body);
    }
    errors.sort_by_key(|(s, _, _)| (s.file, s.line, s.col));
    errors.dedup_by(|a, b| a.0.line == b.0.line && a.0.col == b.0.col && a.1 == b.1);
    for (span, msg, note) in errors {
        ck.dg.error_note(span, msg, note);
    }
    ck.drops = drops;
    ck.moved = moved;
    ck.consumed = consumed;
    ck.if_leaves = if_leaves;
}

/// Does destroying a value of this type run code? A struct with a `drop`,
/// or a struct / array that contains one.
pub(crate) fn nontrivial_in(tcx: &TypeCtx, drops: &HashSet<usize>, t: &Type, depth: u32) -> bool {
    if depth > 32 {
        return false;
    }
    match t {
        Type::Struct(i) => {
            if drops.contains(i) {
                return true;
            }
            match tcx.structs.get(*i) {
                Some(s) => s.fields.iter().any(|f| nontrivial_in(tcx, drops, &f.ty, depth + 1)),
                None => false,
            }
        }
        Type::Array(inner, _) => nontrivial_in(tcx, drops, inner, depth + 1),
        _ => false,
    }
}

/// The structs that have a `drop` of their own.
pub(crate) fn drop_types(tcx: &TypeCtx, fns: &HashMap<String, FnSig>) -> HashSet<usize> {
    let mut out = HashSet::default();
    for (i, s) in tcx.structs.iter().enumerate() {
        let prefix = s.name.strip_prefix("gc ").unwrap_or(&s.name);
        if fns.contains_key(&format!("{}__drop", prefix)) {
            out.insert(i);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum St {
    Live,
    /// Moved at this place.
    Moved(Span),
}

struct Var {
    name: String,
    nt: bool,
    state: St,
    /// Loop nesting where it was declared.
    loop_depth: u32,
    /// `match` nesting where it was declared (r197).
    cond_depth: u32,
    /// r1745: a closure bound to this name borrows these variables
    borrows: Vec<usize>,
    /// r1744: a captured value, seen from inside the closure body
    captured: bool,
}

struct Walk<'a> {
    tcx: &'a TypeCtx,
    fns: &'a HashMap<String, FnSig>,
    tys: &'a [Type],
    drops: &'a HashSet<usize>,
    vars: Vec<Var>,
    loop_depth: u32,
    cond_depth: u32,
    in_defer: u32,
    /// Inside the value of `x = ..`: `x` and the nesting of that statement.
    renewed: Option<(usize, u32, u32)>,
    errors: &'a mut Vec<(Span, String, String)>,
    /// Out: identifier expressions that move a variable.
    moved: &'a mut HashSet<ExprId>,
    /// Out: the same for every move-only value, with or without a `drop`.
    consumed: &'a mut HashSet<ExprId>,
    /// Out: per `if` (key: id of the condition) which branches leave.
    if_leaves: &'a mut HashMap<ExprId, (bool, bool)>,
}

impl<'a> Walk<'a> {
    fn declare(&mut self, name: &str, nt: bool) {
        self.vars.push(Var {
            name: name.to_string(),
            nt,
            state: St::Live,
            loop_depth: self.loop_depth,
            cond_depth: self.cond_depth,
            borrows: Vec::new(),
            captured: false,
        });
    }

    fn lookup(&self, name: &str) -> Option<usize> {
        self.vars.iter().rposition(|v| v.name == name)
    }

    fn err(&mut self, span: Span, msg: String, note: &str) {
        self.errors.push((span, msg, note.to_string()));
    }

    /// Does destroying a value of this type run code?
    fn nontrivial(&self, t: &Type) -> bool {
        self.nontrivial_d(t, 0)
    }

    fn nontrivial_d(&self, t: &Type, depth: u32) -> bool {
        nontrivial_in(self.tcx, self.drops, t, depth)
            || (crate::moveonly::enabled() && crate::moveonly::is_move_only(self.tcx, t, depth))
    }

    fn has_drop(&self, e: &Expr) -> bool {
        match self.ty(e) {
            Some(t) => nontrivial_in(self.tcx, self.drops, t, 0),
            None => false,
        }
    }

    fn ty(&self, e: &Expr) -> Option<&'a Type> {
        self.tys.get(e.id as usize)
    }

    fn is_nt(&self, e: &Expr) -> bool {
        match self.ty(e) {
            Some(t) => self.nontrivial(t),
            None => false,
        }
    }

    // ------------------------------------------------------------ statements

    /// Returns true when the block surely leaves (return/break/continue).
    fn block(&mut self, b: &Block) -> bool {
        let mark = self.vars.len();
        let mut leaves = false;
        for s in &b.stmts {
            if self.stmt(s) {
                leaves = true;
            }
        }
        self.vars.truncate(mark);
        leaves
    }

    /// A block whose last expression is its value: the value is handed over.
    fn block_value(&mut self, b: &Block) -> bool {
        let mark = self.vars.len();
        let mut leaves = false;
        let last = b.stmts.len().wrapping_sub(1);
        for (i, s) in b.stmts.iter().enumerate() {
            match s {
                Stmt::Expr(e) if i == last => self.consume(e),
                _ => leaves |= self.stmt(s),
            }
        }
        self.vars.truncate(mark);
        leaves
    }

    fn states(&self, n: usize) -> Vec<St> {
        self.vars.iter().take(n).map(|v| v.state).collect()
    }

    fn set_states(&mut self, s: &[St]) {
        for (v, st) in self.vars.iter_mut().zip(s.iter()) {
            v.state = *st;
        }
    }

    fn stmt(&mut self, s: &Stmt) -> bool {
        match s {
            Stmt::Let { name, init, .. } => {
                self.consume(init);
                let nt = self.is_nt(init);
                let borrows = self.borrowed_by(init);
                self.declare(name, nt);
                if let Some(v) = self.vars.last_mut() {
                    v.borrows = borrows;
                }
                false
            }
            Stmt::Assign { target, value, .. } => {
                let assigned = match &target.kind {
                    ExprKind::Ident(n) => self.lookup(n),
                    _ => None,
                };
                let outer = std::mem::replace(
                    &mut self.renewed,
                    assigned.map(|i| (i, self.loop_depth, self.cond_depth)),
                );
                self.consume(value);
                self.renewed = outer;
                if let Some(i) = assigned {
                    // a new value revives the name
                    self.vars[i].state = St::Live;
                    return false;
                }
                self.read(target);
                false
            }
            Stmt::AssignOp { target, value, .. } => {
                self.read(value);
                self.read(target);
                false
            }
            Stmt::Step { target, .. } => {
                self.read(target);
                false
            }
            Stmt::If { cond, then, els, span } => {
                self.read(cond);
                let n = self.vars.len();
                let before = self.states(n);
                let then_leaves = self.block(then);
                let after_then = self.states(n);
                self.set_states(&before);
                let else_leaves = match els {
                    Some(e) => self.stmt(e),
                    None => false,
                };
                self.if_leaves.insert(cond.id, (then_leaves, else_leaves));
                let after_else = self.states(n);
                self.merge(*span, n, &before, then_leaves, &after_then, else_leaves, &after_else);
                then_leaves && else_leaves
            }
            Stmt::While { cond, body, .. } => {
                self.loop_depth += 1;
                self.read(cond);
                self.block(body);
                self.loop_depth -= 1;
                false
            }
            Stmt::For { name, start, end, body, .. } => {
                self.read(start);
                self.read(end);
                self.loop_depth += 1;
                let mark = self.vars.len();
                self.declare(name, false);
                self.block(body);
                self.vars.truncate(mark);
                self.loop_depth -= 1;
                false
            }
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    self.consume(v);
                }
                true
            }
            Stmt::Break(_) | Stmt::Continue(_) => true,
            Stmt::Defer(inner, _, _) => {
                self.in_defer += 1;
                self.stmt(inner);
                self.in_defer -= 1;
                false
            }
            Stmt::Expr(e) => {
                if matches!(e.kind, ExprKind::Call(..)) && self.is_nt(e) {
                    self.err(
                        e.span,
                        "the result of this call owns a value that is thrown away".to_string(),
                        "bind it with 'let' (it is dropped at the end of the block) or pass it on",
                    );
                }
                self.consume(e);
                false
            }
            Stmt::Block(b) => self.block(b),
            Stmt::Error(_) => false,
        }
    }

    /// The state after an `if`: what the branches that do not leave agree on.
    #[allow(clippy::too_many_arguments)]
    fn merge(
        &mut self,
        span: Span,
        n: usize,
        before: &[St],
        then_leaves: bool,
        a: &[St],
        else_leaves: bool,
        b: &[St],
    ) {
        if then_leaves && else_leaves {
            self.set_states(before);
            return;
        }
        if then_leaves {
            self.set_states(b);
            return;
        }
        if else_leaves {
            self.set_states(a);
            return;
        }
        let mut out: Vec<St> = Vec::with_capacity(n);
        for i in 0..n {
            let (x, y) = (a[i], b[i]);
            match (x, y) {
                (St::Live, St::Live) => out.push(St::Live),
                (St::Moved(s), St::Moved(_)) => out.push(St::Moved(s)),
                (St::Moved(s), St::Live) | (St::Live, St::Moved(s)) => {
                    if self.vars[i].nt {
                        let name = self.vars[i].name.clone();
                        self.err(
                            span,
                            format!("'{}' is moved in only one branch", name),
                            "move it in every branch (or leave through return/break/continue \
                             in the other): a conditional move would need a run-time flag",
                        );
                    }
                    out.push(St::Moved(s));
                }
            }
        }
        self.set_states(&out);
    }

    // ----------------------------------------------------------- expressions

    /// The value of `e` is handed over: a non-trivial place is MOVED.
    fn consume(&mut self, e: &Expr) {
        if !self.is_nt(e) {
            self.read(e);
            return;
        }
        match &e.kind {
            ExprKind::Ident(n) => {
                if let Some(i) = self.lookup(n) {
                    self.move_var(i, e.span);
                    if self.vars[i].nt {
                        self.consumed.insert(e.id);
                        if self.has_drop(e) {
                            self.moved.insert(e.id);
                        }
                    }
                }
            }
            ExprKind::Field(b, ..) if self.owns_only(b) => self.consume(b),
            ExprKind::Field(b, ..) => {
                self.err(
                    e.span,
                    "cannot move a field out of its owner".to_string(),
                    "partial moves are not supported: move the whole value or pass '&' / 'inout'",
                );
                self.read(b);
            }
            ExprKind::Index(b, i) => {
                self.err(
                    e.span,
                    "cannot move an element out of an array".to_string(),
                    "pass '&' / 'inout' of the element instead",
                );
                self.read(b);
                self.read(i);
            }
            ExprKind::Unary(UnOp::Deref, b) => {
                self.err(
                    e.span,
                    "cannot move out of memory behind a pointer".to_string(),
                    "the pointer does not own the value",
                );
                self.read(b);
            }
            ExprKind::IfElse(c, a, b) => {
                self.read(c);
                let n = self.vars.len();
                let before = self.states(n);
                self.consume(a);
                let sa = self.states(n);
                self.set_states(&before);
                self.consume(b);
                let sb = self.states(n);
                self.merge(e.span, n, &before, false, &sa, false, &sb);
            }
            _ => self.read(e),
        }
    }

    /// r1734: `o.unwrap()` hands the payload out of `o`: with a move-only payload it ends `o`.
    fn takes_payload(&mut self, name: &str, args: &[Expr]) -> bool {
        let (Some(m), Some(recv)) = (crate::impls::method_name(name), args.first()) else { return false };
        let Some(t) = self.ty(recv) else { return false };
        let Some((full, _)) = crate::impls::target_of(self.tcx, self.fns, m, t) else { return false };
        if !crate::moveonly::takes_payload(&full) {
            return false;
        }
        let behind = match t {
            Type::Ptr { inner, .. } => self.nontrivial(inner),
            _ => self.is_nt(recv) && !matches!(recv.kind, ExprKind::Ident(_) | ExprKind::Call(..)),
        };
        if behind {
            self.err(
                recv.span,
                "cannot move out of memory behind a pointer".to_string(),
                "the pointer does not own the value",
            );
        }
        true
    }

    /// r1734: a local without a `drop` whose fields are trivial except for one. Moving that
    /// field out (`return o.val`) ends the local as a whole, nothing is left to destroy.
    fn owns_only(&self, b: &Expr) -> bool {
        let (ExprKind::Ident(_), Some(Type::Struct(i))) = (&b.kind, self.ty(b)) else { return false };
        let Some(s) = self.tcx.structs.get(*i) else { return false };
        !self.has_drop(b) && s.fields.iter().filter(|f| self.nontrivial(&f.ty)).count() == 1
    }

    /// The variable `i` hands its value over at `span`.
    fn move_var(&mut self, i: usize, span: Span) {
        let name = self.vars[i].name.clone();
        self.use_var(i, span, &name);
        // `x = f(x)`: alive again when the statement is done.
        let renewed = self.renewed == Some((i, self.loop_depth, self.cond_depth));
        if self.vars[i].captured {
            self.err(
                span,
                format!("'{}' is moved out of the closure that captures it", name),
                "the closure can be called again; pass '&' / 'inout' of it instead",
            );
        } else if self.in_defer > 0 {
            self.err(
                span,
                format!("'{}' is moved inside 'defer'", name),
                "moving a value in a deferred statement is not supported yet",
            );
        } else if !renewed && self.vars[i].loop_depth < self.loop_depth {
            self.err(
                span,
                format!("'{}' is moved inside a loop", name),
                "it would be used again in the next round; move it before the loop \
                 or create it inside",
            );
        } else if !renewed && self.vars[i].cond_depth < self.cond_depth {
            self.err(
                span,
                format!("'{}' is moved inside a 'match' arm", name),
                "only one arm would move it: move it before the 'match' or create it \
                 inside the arm",
            );
        }
        if self.vars[i].nt {
            self.vars[i].state = St::Moved(span);
        }
    }

    /// The owners a closure captures, as (name, moved into the record).
    fn captured_owners(&self, d: &LambdaDecl) -> Vec<(String, bool)> {
        let info = crate::fnval::closure_info(d.id);
        let all = info.into_iter().flat_map(|i| i.captures);
        let owners = all.filter(|c| self.nontrivial(&c.ty));
        owners.map(|c| (c.name, c.mode == crate::capture::Mode::Move)).collect()
    }

    /// The variables a closure literal borrows; every later use of the closure uses them.
    fn borrowed_by(&self, e: &Expr) -> Vec<usize> {
        let ExprKind::Lambda(d) = &e.kind else { return Vec::new() };
        let owners = self.captured_owners(d);
        owners.iter().filter(|(_, moved)| !moved).filter_map(|(n, _)| self.lookup(n)).collect()
    }

    fn use_borrows(&mut self, i: usize, span: Span) {
        for b in self.vars[i].borrows.clone() {
            let name = self.vars[b].name.clone();
            self.use_var(b, span, &name);
        }
    }

    fn use_var(&mut self, i: usize, span: Span, name: &str) {
        if let St::Moved(at) = self.vars[i].state {
            self.err(
                span,
                format!("use of moved value '{}'", name),
                &format!("it was moved at line {}:{} and not given a new value", at.line, at.col),
            );
        }
    }

    /// A temporary that owns a value with a `drop` is only ever handed over:
    /// looking into it (`mk().f`, `mk().m()` with a borrowing receiver) would
    /// leave nobody to destroy it.
    fn temp_check(&mut self, e: &Expr) {
        let temp = !matches!(
            e.kind,
            ExprKind::Ident(_) | ExprKind::Field(..) | ExprKind::Index(..)
        ) && !matches!(e.kind, ExprKind::Unary(UnOp::Deref, _));
        // a lock guard is the exception: the lowering drops it with the statement (guard.rs)
        let guard = self.ty(e).is_some_and(|t| crate::guard::is_guard_type(self.tcx, t));
        if temp && self.has_drop(e) && !guard {
            self.err(
                e.span,
                "a temporary that owns a value with a 'drop' is looked into".to_string(),
                "bind it with 'let' first (it is then dropped at the end of the block)",
            );
        }
    }

    /// `e` is looked at, not handed over.
    fn check_field_binds(&mut self, def: &crate::sema_match::EnumDef, subs: &[crate::sema_match::Pattern], fields: &[Type]) {
        use crate::sema_match::Pattern;
        for (sub, t) in subs.iter().zip(fields) {
            match sub {
                Pattern::Bind(n, sp) if self.nontrivial(t) => self.err(
                    *sp,
                    format!("'{}' would be a second owner of a value with a 'drop'", n),
                    "the matched value still owns it: bind it with '_' (binding a part that has a 'drop' is not supported yet)",
                ),
                Pattern::Tuple(..) => {
                    if let Some(tuple) = crate::match_tuple::shape(self.tcx, t) {
                        self.check_payload_binds(&tuple, sub);
                    }
                }
                _ => self.check_payload_binds(def, sub),
            }
        }
    }

    /// r200: a pattern may not bind a payload that has a `drop` by value --
    /// the binding would be a second owner of the value the enum still owns.
    fn check_payload_binds(&mut self, def: &crate::sema_match::EnumDef, pat: &crate::sema_match::Pattern) {
        use crate::sema_match::Pattern;
        match pat {
            Pattern::Variant { vname, subs, .. } => {
                if let Some(v) = def.variants.iter().find(|v| &v.name == vname) {
                    self.check_field_binds(def, subs, &v.fields);
                }
            }
            Pattern::Tuple(subs, _) => {
                if let Some(v) = def.variants.first() {
                    self.check_field_binds(def, subs, &v.fields);
                }
            }
            Pattern::Or(alts, _) => {
                for a in alts {
                    self.check_payload_binds(def, a);
                }
            }
            _ => {}
        }
    }

    fn read(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident(n) => {
                if let Some(i) = self.lookup(n) {
                    self.use_var(i, e.span, n);
                    self.use_borrows(i, e.span);
                }
            }
            ExprKind::Field(b, ..) => {
                self.temp_check(b);
                self.read(b);
            }
            ExprKind::Index(b, i) => {
                self.temp_check(b);
                self.read(b);
                self.read(i);
            }
            ExprKind::Unary(_, a) | ExprKind::Cast(a, _) | ExprKind::Text(_, a) => self.read(a),
            ExprKind::Binary(_, a, b) => {
                self.read(a);
                self.read(b);
            }
            ExprKind::ArrayRepeat(a, b) => {
                self.consume(a);
                self.read(b);
            }
            ExprKind::Named(_, v, _) => self.read(v),
            ExprKind::IfElse(c, a, b) => {
                self.read(c);
                let n = self.vars.len();
                let before = self.states(n);
                self.read(a);
                let sa = self.states(n);
                self.set_states(&before);
                self.read(b);
                let sb = self.states(n);
                self.merge(e.span, n, &before, false, &sa, false, &sb);
            }
            ExprKind::Call(name, _, _)
                if crate::sema_match::match_index_of(name)
                    .and_then(crate::sema_match::match_info)
                    .is_some() =>
            {
                // r197: a `match` is a call to a registered body. The arms are
                // alternatives: nothing declared outside may be moved inside.
                let info = crate::sema_match::match_index_of(name)
                    .and_then(crate::sema_match::match_info)
                    .unwrap();
                self.read(&info.subject);
                let def = match self.ty(&info.subject) {
                    Some(t @ Type::Struct(i)) => crate::sema_match::enum_by_struct(*i).or_else(|| crate::match_tuple::shape(self.tcx, t)),
                    _ => None,
                };
                // A value block is a one-arm registry entry that always runs, so it
                // may move what was declared outside it.
                let branches = u32::from(info.kind != crate::sema_match::MatchKind::Block);
                self.cond_depth += branches;
                for arm in &info.arms {
                    if let Some(def) = &def {
                        self.check_payload_binds(def, &arm.pat);
                    }
                    let mark = self.vars.len();
                    let mut names = Vec::new();
                    pattern_names(&arm.pat, &mut names);
                    for n in &names {
                        self.declare(n, false);
                    }
                    if info.kind == crate::sema_match::MatchKind::Stmt {
                        self.block(&arm.body);
                    } else {
                        self.block_value(&arm.body);
                    }
                    self.vars.drain(mark..);
                }
                self.cond_depth -= branches;
            }
            ExprKind::Call(name, args, _) if name == crate::foreach::LEN => {
                // `for x in array`: the length is only looked at.
                for a in args {
                    self.read(a);
                }
            }
            ExprKind::Call(name, args, _) => {
                if let Some(i) = self.lookup(name) {
                    self.use_borrows(i, e.span);
                }
                let by_address_recv = match crate::impls::method_name(name) {
                    Some(m) => {
                        let recv = args.first().and_then(|a| self.ty(a));
                        match recv {
                            Some(t) => crate::impls::target_of(self.tcx, self.fns, m, t)
                                .map(|(_, addr)| addr)
                                .unwrap_or_else(|| crate::impls::field_fn(self.tcx, t, m).is_some()),
                            None => false,
                        }
                    }
                    None => false,
                };
                let by_address_recv = by_address_recv
                    || match args.first().and_then(|a| self.ty(a)) {
                        Some(t) => {
                            crate::foreach::is_vec_slice(self.tcx, self.fns, name, t, args.len())
                                || crate::foreach::vec_sugar(self.tcx, self.fns, name, t, args.len()).is_some()
                        }
                        None => false,
                    };
                let slice_assign = match args.first().and_then(|a| self.ty(a)) {
                    Some(t) => matches!(
                        crate::foreach::vec_sugar(self.tcx, self.fns, name, t, args.len()),
                        Some(crate::foreach::VecSugar::Assign | crate::foreach::VecSugar::AssignStep)
                    ),
                    None => false,
                };
                let ends_receiver = crate::impls::method_name(name) == Some("drop")
                    || self.takes_payload(name, args);
                for (i, a) in args.iter().enumerate() {
                    if i == 0 && by_address_recv {
                        if ends_receiver && matches!(a.kind, ExprKind::Ident(_)) && self.is_nt(a) {
                            self.consume(a);
                        } else {
                            self.temp_check(a);
                            self.read(a);
                        }
                    } else if slice_assign {
                        self.read(a);
                    } else {
                        self.consume(a);
                    }
                }
            }
            ExprKind::Syscall(args) | ExprKind::ArrayLit(args) => {
                for a in args {
                    self.consume(a);
                }
            }
            ExprKind::StructLit(_, fields, _) => {
                for (_, a, _) in fields {
                    self.consume(a);
                }
            }
            ExprKind::Lambda(d) => {
                // A closure body is a function of its own: its own locals are
                // checked from scratch, a captured owner cannot be moved out.
                let owners = self.captured_owners(d);
                for (name, moved) in &owners {
                    match self.lookup(name) {
                        Some(i) if *moved => self.move_var(i, e.span),
                        Some(i) => self.use_var(i, e.span, name),
                        None => {}
                    }
                }
                let mut inner = Walk {
                    tcx: self.tcx,
                    fns: self.fns,
                    tys: self.tys,
                    drops: self.drops,
                    vars: Vec::new(),
                    loop_depth: 0,
                    cond_depth: 0,
                    in_defer: 0,
                    renewed: None,
                    errors: &mut *self.errors,
                    moved: &mut *self.moved,
                    consumed: &mut *self.consumed,
                    if_leaves: &mut *self.if_leaves,
                };
                for (name, _) in &owners {
                    inner.declare(name, true);
                    if let Some(v) = inner.vars.last_mut() {
                        v.captured = true;
                    }
                }
                for p in &d.params {
                    inner.declare(&p.name, false);
                }
                inner.block(&d.body);
            }
            ExprKind::Float(..)
            | ExprKind::FloatF32(_)
            | ExprKind::Int(_)
            | ExprKind::Bool(_) => {}
        }
    }
}

/// The names a pattern binds (r197).
pub(crate) fn pattern_names(p: &crate::sema_match::Pattern, out: &mut Vec<String>) {
    use crate::sema_match::Pattern;
    match p {
        Pattern::Bind(n, _) => out.push(n.clone()),
        Pattern::Variant { subs, .. } | Pattern::Tuple(subs, _) => {
            for s in subs {
                pattern_names(s, out);
            }
        }
        Pattern::Or(alts, _) => {
            for a in alts {
                pattern_names(a, out);
            }
        }
        _ => {}
    }
}
