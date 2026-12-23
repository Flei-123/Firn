//! Which calls free or move the buffer behind an argument.
//!
//! Only the primitives are listed. Everything else (`rt.buf_push`, `v.push`, a
//! helper of the user) follows from its body: a function that hands its
//! parameter on to such a call invalidates it as well.

use super::path::arg_path;
use super::state::Cause;
use super::views::Types;
use crate::ast::{Expr, ExprKind, FnDecl, Program};
use crate::fx::HashMap;
use crate::refparam::walk_exprs;
use std::rc::Rc;

const PRIMITIVES: &[(&str, Cause)] = &[("rt__buf_grow", Cause::Grown), ("rt__buf_free", Cause::Freed)];
const GENERIC_PRIMITIVES: &[(&str, Cause)] = &[("vec_grow__", Cause::Grown), ("vec_free__", Cause::Freed)];
/// Deeper paths are not followed: a recursive type would never end.
const MAX_FIELD_DEPTH: usize = 3;

/// One effect of a call: argument number, path below the argument (`.buf` or empty), what happens.
#[derive(Clone, PartialEq)]
pub(super) struct Effect {
    pub arg: usize,
    pub below: String,
    pub cause: Cause,
}

pub(super) struct Effects<'a> {
    funcs: HashMap<&'a str, &'a FnDecl>,
    known: HashMap<&'a str, Rc<Vec<Effect>>>,
}

fn primitive(name: &str) -> Option<Cause> {
    let exact = PRIMITIVES.iter().find(|(n, _)| *n == name);
    exact.or_else(|| GENERIC_PRIMITIVES.iter().find(|(p, _)| name.starts_with(p))).map(|(_, c)| *c)
}

fn callee(name: &str, args: &[Expr], ty: &Types) -> Option<String> {
    let Some(method) = crate::impls::method_name(name) else { return Some(name.to_string()) };
    let recv = args.first().and_then(|a| ty.of(a))?;
    crate::impls::target_of(ty.tcx, ty.fns, method, recv).map(|(full, _)| full)
}

fn is_slice_assign(name: &str) -> bool {
    crate::impls::method_name(name) == Some(crate::parser::SLICE_ASSIGN)
}

impl<'a> Effects<'a> {
    pub fn new(prog: &'a Program) -> Self {
        let mut funcs: HashMap<&'a str, &'a FnDecl> = HashMap::default();
        for f in &prog.funcs {
            funcs.entry(f.name.as_str()).or_insert(f);
        }
        Effects { funcs, known: HashMap::default() }
    }

    /// The effects of a call on the places its arguments name.
    pub fn of_call(&mut self, name: &str, args: &[Expr], ty: &Types) -> Vec<(String, Cause)> {
        if is_slice_assign(name) {
            return args.first().and_then(arg_path).map(|p| (p, Cause::Grown)).into_iter().collect();
        }
        let Some(full) = callee(name, args, ty) else { return Vec::new() };
        let effects = self.of_fn(&full, ty);
        let on = |e: &Effect| {
            let path = args.get(e.arg).and_then(arg_path)?;
            Some((format!("{path}{}", e.below), e.cause))
        };
        effects.iter().filter_map(on).collect()
    }

    fn of_fn(&mut self, name: &str, ty: &Types) -> Rc<Vec<Effect>> {
        if let Some(cause) = primitive(name) {
            return Rc::new(vec![Effect { arg: 0, below: String::new(), cause }]);
        }
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        let Some((&key, &f)) = self.funcs.get_key_value(name) else { return Rc::new(Vec::new()) };
        // A recursive call finds this empty entry: it adds nothing new.
        self.known.insert(key, Rc::new(Vec::new()));
        let found = Rc::new(self.of_body(f, ty));
        self.known.insert(key, found.clone());
        found
    }

    fn of_body(&mut self, f: &FnDecl, ty: &Types) -> Vec<Effect> {
        let mut out: Vec<Effect> = Vec::new();
        if f.extern_info.is_some() || !takes_pointer(f, ty) {
            return out;
        }
        walk_exprs(&f.body, &mut |e| {
            let ExprKind::Call(name, args, _) = &e.kind else { return };
            for (path, cause) in self.of_call(name, args, ty) {
                let (root, below) = path.split_at(path.find('.').unwrap_or(path.len()));
                let Some(arg) = f.params.iter().position(|p| p.name == root) else { continue };
                let effect = Effect { arg, below: below.to_string(), cause };
                if below.matches('.').count() <= MAX_FIELD_DEPTH && !out.contains(&effect) {
                    out.push(effect);
                }
            }
        });
        out
    }
}

fn takes_pointer(f: &FnDecl, ty: &Types) -> bool {
    ty.fns.get(&f.name).is_some_and(|sig| sig.params.iter().any(|t| t.is_ptr()))
}
