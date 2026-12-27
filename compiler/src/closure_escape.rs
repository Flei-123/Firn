// SPDX-License-Identifier: MPL-2.0
//! Which closures never leave the function that creates them (r673, r1743)?
//!
//! Such a closure keeps its record in the frame and may borrow what it captures; every
//! other one needs a GC record and owns copies. The question is answered on the finished
//! AST (after `lambda.rs`, before the type check), conservatively and by position:
//!
//! * a lambda passed directly to a parameter that stays: `v.map(|x| x * k)`;
//! * a lambda bound by `let f = |x| ..` when `f` is only called or passed to such parameters.
//!
//! A parameter of type `fn(..)` stays when the body of its function does nothing else with it
//! either. That is a fixpoint over the program: `for_each` may hand its callback to `each`.
//! A method call is resolved by name only, so EVERY method of that name has to agree, those a
//! partial check (`recheck/`) does not see included.

use crate::ast::*;
use crate::fx::{HashMap, HashSet};
use crate::recheck::{self, Topic};
use std::cell::{OnceCell, RefCell};

thread_local! {
    static STAYS: RefCell<HashSet<u32>> = RefCell::new(HashSet::default());
    /// call argument that is the name of a `let` bound closure -> id of the closure
    static BOUND: RefCell<HashMap<ExprId, u32>> = RefCell::new(HashMap::default());
}

pub(crate) fn hook_reset() {
    STAYS.with(|s| s.borrow_mut().clear());
    BOUND.with(|b| b.borrow_mut().clear());
}

/// Does the closure with this id stay inside the function that creates it?
pub(crate) fn stays(id: u32) -> bool {
    STAYS.with(|s| s.borrow().contains(&id))
}

/// The closure a call argument is: a literal, or the name of one bound by `let`.
pub(crate) fn argument_closure(a: &Expr) -> Option<u32> {
    match &a.kind {
        ExprKind::Lambda(d) => Some(d.id),
        ExprKind::Ident(_) => BOUND.with(|b| b.borrow().get(&a.id).copied()),
        _ => None,
    }
}

pub(crate) fn analyse(prog: &Program) {
    let mut params = Params::new(prog);
    loop {
        let mut changed = false;
        for (i, f) in prog.funcs.iter().enumerate() {
            if params.kept.get(&i).is_some_and(|k| k.contains(&true)) {
                let leaked = Walk::run(&params, f).leaked_params();
                changed |= params.release(i, &leaked);
            }
        }
        if !changed {
            break;
        }
    }
    params.note_kept(prog);
    let mut found: HashSet<u32> = HashSet::default();
    let mut bound: HashMap<ExprId, u32> = HashMap::default();
    for f in &prog.funcs {
        let mut w = Walk::run(&params, f);
        bound.extend(std::mem::take(&mut w.bound));
        found.extend(w.staying_closures());
    }
    BOUND.with(|b| *b.borrow_mut() = bound);
    STAYS.with(|s| *s.borrow_mut() = found);
}

/// What is known about the `fn(..)` parameters of all functions.
struct Params<'a> {
    by_name: HashMap<&'a str, usize>,
    by_method: HashMap<&'a str, Vec<usize>>,
    /// number of parameters per function
    arity: Vec<usize>,
    /// function -> per parameter: a `fn(..)` value that stays inside the call
    kept: HashMap<usize, Vec<bool>>,
    /// names of struct fields with a `fn(..)` type: `x.f(..)` may call one of them
    fn_fields: HashSet<&'a str>,
    /// functions a partial check left out, by method name
    elsewhere: OnceCell<HashMap<String, Vec<Elsewhere>>>,
}

struct Elsewhere {
    arity: usize,
    /// numbers of the parameters that stay
    kept: Vec<u8>,
}

impl<'a> Params<'a> {
    fn new(prog: &'a Program) -> Params<'a> {
        let is_fn = |t: &TypeExpr| matches!(t, TypeExpr::Fn { .. });
        let mut p = Params {
            by_name: HashMap::default(),
            by_method: HashMap::default(),
            arity: prog.funcs.iter().map(|f| f.params.len()).collect(),
            kept: HashMap::default(),
            fn_fields: HashSet::default(),
            elsewhere: OnceCell::new(),
        };
        for (i, f) in prog.funcs.iter().enumerate() {
            p.by_name.insert(&f.name, i);
            // `Vec__i64__map__f64` is the method `map__f64`: where the type name ends is not
            // visible, so the function counts for every possible split
            for (at, sep) in f.name.match_indices(crate::impls::SEP) {
                p.by_method.entry(&f.name[at + sep.len()..]).or_default().push(i);
            }
            // an `async fn` keeps its arguments in the coroutine, beyond the call
            if crate::asyncfn::is_async(f) || !f.params.iter().any(|q| is_fn(&q.ty)) {
                continue;
            }
            if f.has_body() {
                p.kept.insert(i, f.params.iter().map(|q| is_fn(&q.ty)).collect());
            } else if f.passed() {
                let kept = recheck::fact(Topic::Callbacks, &f.name);
                p.kept.insert(i, (0..f.params.len()).map(|n| kept.contains(&(n as u8))).collect());
            }
        }
        for (name, t, _) in prog.structs.iter().flat_map(|s| &s.fields) {
            if is_fn(t) {
                p.fn_fields.insert(name);
            }
        }
        p
    }

    fn note_kept(&self, prog: &Program) {
        for (&i, kept) in &self.kept {
            let numbers = || (0..kept.len()).filter(|&n| kept[n]).map(|n| n as u8).collect();
            recheck::note(Topic::Callbacks, &prog.funcs[i].name, numbers);
        }
    }

    fn elsewhere(&self, method: &str) -> &[Elsewhere] {
        let all = self.elsewhere.get_or_init(|| {
            let mut all: HashMap<String, Vec<Elsewhere>> = HashMap::default();
            recheck::each_other_function(|name, arity, state| {
                if self.by_name.contains_key(name) {
                    return;
                }
                for (at, sep) in name.match_indices(crate::impls::SEP) {
                    let kept = state(Topic::Callbacks).to_vec();
                    all.entry(name[at + sep.len()..].to_string()).or_default().push(Elsewhere { arity, kept });
                }
            });
            all
        });
        all.get(method).map_or(&[], Vec::as_slice)
    }

    fn release(&mut self, function: usize, leaked: &[usize]) -> bool {
        let Some(kept) = self.kept.get_mut(&function) else { return false };
        let mut changed = false;
        for &i in leaked {
            changed |= std::mem::replace(&mut kept[i], false);
        }
        changed
    }

    fn keeps(&self, function: usize, param: usize) -> bool {
        self.kept.get(&function).and_then(|k| k.get(param)).copied().unwrap_or(false)
    }

    /// Does argument `i` of the call `name(..)` with `n` arguments stay inside the callee?
    fn argument_stays(&self, name: &str, i: usize, n: usize) -> bool {
        let Some(method) = crate::impls::method_name(name) else {
            return self.by_name.get(name).is_some_and(|&f| self.keeps(f, i));
        };
        if self.fn_fields.contains(method) {
            return false;
        }
        // `Type.m(..)` parses as a method call whose first argument is the type name
        let fits = |arity: usize| arity == n || arity + 1 == n;
        let here = self.by_method.get(method).map_or(&[][..], Vec::as_slice);
        let here = here.iter().filter(|&&f| fits(self.arity[f]));
        let here = here.map(|&f| i + self.arity[f] >= n && self.keeps(f, i + self.arity[f] - n));
        let there = self.elsewhere(method).iter().filter(|f| fits(f.arity));
        let there = there.map(|f| i + f.arity >= n && f.kept.contains(&((i + f.arity - n) as u8)));
        let mut hits = here.chain(there).peekable();
        hits.peek().is_some() && hits.all(|stays| stays)
    }
}

enum Origin {
    Param(usize),
    Closure(u32),
    Other,
}

struct Binding {
    origin: Origin,
    /// closure body the name belongs to; a use from another one is a capture
    body: usize,
    leaked: bool,
}

struct Walk<'a> {
    params: &'a Params<'a>,
    bindings: Vec<Binding>,
    scopes: Vec<HashMap<String, usize>>,
    /// stack of closure bodies whose record may leave (0 = the function itself)
    bodies: Vec<usize>,
    next_body: usize,
    direct: Vec<u32>,
    bound: Vec<(ExprId, u32)>,
}

impl<'a> Walk<'a> {
    fn run(params: &'a Params<'a>, f: &FnDecl) -> Walk<'a> {
        let mut w = Walk {
            params,
            bindings: Vec::new(),
            scopes: vec![HashMap::default()],
            bodies: vec![0],
            next_body: 1,
            direct: Vec::new(),
            bound: Vec::new(),
        };
        for (i, p) in f.params.iter().enumerate() {
            let callback = matches!(p.ty, TypeExpr::Fn { .. });
            w.declare(&p.name, if callback { Origin::Param(i) } else { Origin::Other });
        }
        w.block(&f.body);
        w
    }

    fn leaked_params(&self) -> Vec<usize> {
        let leaked = |b: &Binding| match b.origin {
            Origin::Param(i) if b.leaked => Some(i),
            _ => None,
        };
        self.bindings.iter().filter_map(leaked).collect()
    }

    fn staying_closures(self) -> Vec<u32> {
        let mut out = self.direct;
        out.extend(self.bindings.iter().filter_map(|b| match b.origin {
            Origin::Closure(id) if !b.leaked => Some(id),
            _ => None,
        }));
        out
    }

    fn declare(&mut self, name: &str, origin: Origin) {
        let body = self.bodies[self.bodies.len() - 1];
        self.bindings.push(Binding { origin, body, leaked: false });
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), self.bindings.len() - 1);
        }
    }

    fn lookup(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    /// The name is used; `leaves` = the value goes somewhere this analysis does not follow.
    fn mention(&mut self, name: &str, leaves: bool) {
        let here = self.bodies[self.bodies.len() - 1];
        if let Some(i) = self.lookup(name) {
            let b = &mut self.bindings[i];
            b.leaked |= leaves || b.body != here;
        }
    }

    fn block(&mut self, b: &Block) {
        self.scopes.push(HashMap::default());
        for s in &b.stmts {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let { name, init, .. } => match &init.kind {
                ExprKind::Lambda(d) => {
                    self.closure(d, false);
                    let origin = if d.heap { Origin::Other } else { Origin::Closure(d.id) };
                    self.declare(name, origin);
                }
                _ => {
                    self.expr(init);
                    self.declare(name, Origin::Other);
                }
            },
            Stmt::Assign { target, value, .. } | Stmt::AssignOp { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            Stmt::Step { target, .. } => self.expr(target),
            Stmt::If { cond, then, els, .. } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = els {
                    self.stmt(e);
                }
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond);
                self.block(body);
            }
            Stmt::For { name, start, end, body, .. } => {
                self.expr(start);
                self.expr(end);
                self.scopes.push(HashMap::default());
                self.declare(name, Origin::Other);
                self.block(body);
                self.scopes.pop();
            }
            Stmt::Return { value: Some(v), .. } => self.expr(v),
            Stmt::Defer(inner, _, _) => self.stmt(inner),
            Stmt::Expr(e) => self.expr(e),
            Stmt::Block(b) => self.block(b),
            Stmt::Return { value: None, .. } | Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident(n) => self.mention(n, true),
            ExprKind::Lambda(d) => self.closure(d, false),
            ExprKind::Call(name, args, _) => self.call(name, args),
            _ => {
                crate::ast::walk::children(e, &mut |k| self.expr(k));
            }
        }
    }

    fn call(&mut self, name: &str, args: &[Expr]) {
        if let Some(info) = crate::sema_match::match_index_of(name).and_then(crate::sema_match::match_info) {
            return self.match_arms(&info);
        }
        let through_value = self.lookup(name).is_some();
        self.mention(name, false);
        for (i, a) in args.iter().enumerate() {
            self.note_bound(a);
            let stays = || !through_value && self.params.argument_stays(name, i, args.len());
            match &a.kind {
                ExprKind::Ident(n) if self.is_callback(n) && stays() => self.mention(n, false),
                ExprKind::Lambda(d) => self.closure(d, stays()),
                _ => self.expr(a),
            }
        }
    }

    fn is_callback(&self, name: &str) -> bool {
        let origin = self.lookup(name).map(|i| &self.bindings[i].origin);
        matches!(origin, Some(Origin::Param(_) | Origin::Closure(_)))
    }

    fn note_bound(&mut self, a: &Expr) {
        let ExprKind::Ident(n) = &a.kind else { return };
        if let Some(Origin::Closure(id)) = self.lookup(n).map(|i| &self.bindings[i].origin) {
            self.bound.push((a.id, *id));
        }
    }

    fn match_arms(&mut self, info: &crate::sema_match::MatchInfo) {
        self.expr(&info.subject);
        for arm in &info.arms {
            self.scopes.push(HashMap::default());
            let mut names = Vec::new();
            crate::moves::pattern_names(&arm.pat, &mut names);
            for n in &names {
                self.declare(n, Origin::Other);
            }
            self.block(&arm.body);
            self.scopes.pop();
        }
    }

    /// `stays` = the record of `d` dies with the call it is passed to. Its body then counts as
    /// part of this one: what it captures leaves no further than the names used here.
    fn closure(&mut self, d: &LambdaDecl, stays: bool) {
        let stays = stays && !d.heap;
        if stays {
            self.direct.push(d.id);
        } else {
            self.bodies.push(self.next_body);
            self.next_body += 1;
        }
        self.scopes.push(HashMap::default());
        for p in &d.params {
            self.declare(&p.name, Origin::Other);
        }
        self.block(&d.body);
        self.scopes.pop();
        if !stays {
            self.bodies.pop();
        }
    }
}
