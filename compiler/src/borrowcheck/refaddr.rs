use super::path::place_root;
use super::Finding;
use crate::ast::{ExprKind, Program, UnOp};
use crate::fx::{HashMap, HashSet};
use crate::refparam::walk_exprs;
use crate::sema::Checker;
use crate::types::{Type, TypeCtx};

const MAX_DEPTH: u32 = 8;

/// Does a value of this type keep a `&T` somewhere inside?
fn keeps_reference(tcx: &TypeCtx, t: &Type, depth: u32) -> bool {
    match t {
        Type::Ptr { reference: true, .. } => true,
        Type::Array(e, _) => keeps_reference(tcx, e, depth),
        Type::Struct(i) if depth < MAX_DEPTH => tcx
            .structs
            .get(*i)
            .is_some_and(|s| s.fields.iter().any(|f| keeps_reference(tcx, &f.ty, depth + 1))),
        _ => false,
    }
}

pub(super) fn check(ck: &Checker, prog: &Program, out: &mut Vec<Finding>) {
    let mut sigs: HashMap<&str, &[crate::ast::Param]> = HashMap::default();
    for f in &prog.funcs {
        sigs.entry(f.name.as_str()).or_insert(f.params.as_slice());
    }
    for func in &prog.funcs {
        if crate::escape::has_allow_escape(func) {
            continue;
        }
        let refs: Vec<&str> =
            func.params.iter().filter(|p| p.refk != 0).map(|p| p.name.as_str()).collect();
        if refs.is_empty() {
            continue;
        }
        let mut lent: HashSet<crate::ast::ExprId> = HashSet::default();
        walk_exprs(&func.body, &mut |e| {
            if let ExprKind::Call(name, args, _) = &e.kind {
                // A method call names the method only; its parameters are those of the target.
                let full = crate::impls::call_target(&ck.tcx, &ck.fns, &ck.expr_types, name, args);
                for (i, a) in args.iter().enumerate() {
                    let plain = sigs
                        .get(full.as_deref().unwrap_or(name))
                        .map(|p| p.get(i).map_or(true, |p| p.refk == 0))
                        .unwrap_or(false);
                    if !plain {
                        lent.insert(a.id);
                    }
                }
            }
        });
        // Addresses given out as `&T` are references; the flow check follows them.
        if ck.fns.get(&func.name).is_some_and(|s| keeps_reference(&ck.tcx, &s.ret, 0)) {
            continue;
        }
        walk_exprs(&func.body, &mut |e| {
            let inner = match &e.kind {
                ExprKind::Unary(UnOp::AddrOf | UnOp::InoutOf, inner) => inner,
                _ => return,
            };
            let name = match place_root(inner) {
                Some((n, true)) if refs.contains(&n) => n,
                _ => return,
            };
            if lent.contains(&(e.id)) {
                return;
            }
            out.push(Finding {
                span: e.span,
                msg: format!(
                    "a raw pointer into the target of the reference parameter '{name}' cannot be created"
                ),
                note: format!(
                    "'{name}' is a reference: the pointer would outlive the borrow and the caller's exclusivity ends with the call"
                ),
                help: format!(
                    "pass the place on as '&' / 'inout' argument of a function with a reference parameter, or copy the value; '#[allow_escape]' on '{}' vouches for the function",
                    func.name.replace("__", ".")
                ),
            });
        });
    }
}
