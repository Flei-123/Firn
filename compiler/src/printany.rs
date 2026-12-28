// SPDX-License-Identifier: MPL-2.0
//! `println`, `print` and `eprintln` accept whatever an f-string hole accepts. The wrappers the
//! prelude writes take a `str`; any other argument is handed to the placeholder `io.show(x)`,
//! which the type check resolves to one `io.show_*` step by the type of `x`.

use crate::ast::*;
use crate::fx::{HashMap, HashSet};
use crate::recheck::{self, Topic};
use crate::types::Type;

const SHOW: &str = "io__show";
const SINKS: [&str; 3] = ["io__print_line", "io__print", "io__eprint_line"];

/// The names of the print wrappers: functions that only hand their parameter to a sink.
pub(crate) fn wrappers(prog: &Program) -> HashSet<String> {
    let is_wrapper = |f: &&FnDecl| match (f.params.as_slice(), f.body.stmts.as_slice()) {
        _ if f.passed() => !recheck::fact(Topic::Prints, &f.name).is_empty(),
        ([param], [Stmt::Expr(e)]) => match &e.kind {
            ExprKind::Call(name, args, _) => {
                SINKS.contains(&name.as_str())
                    && matches!(args.as_slice(), [a] if matches!(&a.kind, ExprKind::Ident(n) if *n == param.name))
            }
            _ => false,
        },
        _ => false,
    };
    let names: HashSet<String> = prog.funcs.iter().filter(is_wrapper).map(|f| f.name.clone()).collect();
    names.iter().for_each(|name| recheck::note(Topic::Prints, name, || vec![1]));
    names
}

/// Wraps the argument of a call to a wrapper in `io.show(..)`. Text literals and f-strings are
/// a `str` already and stay as they are.
pub(crate) fn wrap_argument(next: &mut u32, rets: &HashMap<String, TypeExpr>, args: &mut [Expr]) {
    let [arg] = args else { return };
    let is_text = matches!(arg.kind, ExprKind::Text(..)) || crate::fmtstr::is_builder(rets, arg);
    let is_wrapped = matches!(&arg.kind, ExprKind::Call(name, _, _) if name == SHOW);
    if is_text || is_wrapped {
        return;
    }
    let span = arg.span;
    let id = *next;
    *next += 1;
    let placeholder = Expr { id, span, kind: ExprKind::Bool(false) };
    let inner = std::mem::replace(arg, placeholder);
    arg.kind = ExprKind::Call(SHOW.to_string(), vec![inner], span);
}

/// Is `name` the placeholder?
pub(crate) fn is_show(name: &str) -> bool {
    name == SHOW
}

/// Is `t` the builder an f-string evaluates to?
pub(crate) fn is_builder(t: &Type, type_name: &str) -> bool {
    matches!(t, Type::Struct(_)) && (type_name == "Fmt" || type_name.ends_with("__Fmt"))
}

/// The step that turns a value of type `t` into a `str`.
pub(crate) fn show_step(t: &Type, type_name: &str) -> Option<&'static str> {
    Some(match t {
        _ if crate::strtype::is_str_like(t) => "io__show_str",
        _ if t.is_concrete_int() && t.is_signed() => "io__show_number",
        _ if t.is_concrete_int() => "io__show_u64",
        Type::Bool => "io__show_bool",
        Type::Char => "io__show_scalar",
        Type::F64 => "io__show_f64",
        Type::F32 => "io__show_f32",
        _ if is_builder(t, type_name) => "io__show_builder",
        _ => return None,
    })
}
