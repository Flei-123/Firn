// SPDX-License-Identifier: MPL-2.0
//! The text of one property: `__prop_body<i>` builds one input and calls the
//! function, `__prop_test<i>` is the case the runner knows.

use std::fmt::Write;

use super::generators::{spell, Generators};
use super::library::Library;
use crate::ast::{FnDecl, Param, TypeExpr};

/// One parameter of the function under test.
struct Argument {
    name: String,
    ty: String,
    generator: usize,
    /// how it is passed: empty, `&` or `inout `
    prefix: &'static str,
}

fn argument(p: &Param, gens: &mut Generators) -> Result<Argument, String> {
    let (value, prefix) = match &p.ty {
        TypeExpr::Ptr { inner, .. } if p.refk == 2 => (inner.as_ref(), "inout "),
        TypeExpr::Ptr { inner, reference, .. } if p.refk == 1 || *reference => (inner.as_ref(), "&"),
        other => (other, ""),
    };
    let about = |why: String| format!("parameter '{}': {why}", p.name);
    let generator = gens.of(value).map_err(about)?;
    Ok(Argument { name: p.name.clone(), ty: spell(value).map_err(about)?, generator, prefix })
}

/// `let p0: T = ..` per argument; returns the call arguments.
fn declare(out: &mut String, letter: char, args: &[Argument], mut describe: impl FnMut(&mut String, usize)) -> String {
    let mut passed = Vec::with_capacity(args.len());
    for (i, a) in args.iter().enumerate() {
        describe(out, i);
        let word = if a.prefix == "inout " { "var" } else { "let" };
        let _ = writeln!(out, "    {word} {letter}{i}: {} = __prop_gen{}()", a.ty, a.generator);
        passed.push(format!("{}{letter}{i}", a.prefix));
    }
    passed.join(", ")
}

/// Builds the input once without a word to see whether `requires` holds, then rewinds.
fn filter(out: &mut String, lib: &Library, pre: &str, args: &[Argument]) {
    let _ = writeln!(out, "    let mark: u64 = {}()\n    {}()", lib.name("prop_mark"), lib.name("prop_show_off"));
    let passed = declare(out, 'p', args, |_, _| {});
    let _ = writeln!(out, "    if !{pre}({passed}) {{\n        {}()\n    }}", lib.name("prop_reject"));
    let _ = writeln!(out, "    {}(mark)\n    {}()", lib.name("prop_rewind"), lib.name("prop_show_on"));
}

pub(super) struct Property<'a> {
    pub index: usize,
    /// the name the report and `--test-replay` use
    pub name: &'a str,
    pub function: &'a FnDecl,
    pub precondition: Option<String>,
    /// `firnc --test <file>`
    pub command: &'a str,
    /// empty, or `=` and the choices to run again
    pub replay: &'a str,
}

/// The functions of one property, or why a parameter cannot be generated.
pub(super) fn write(property: &Property, gens: &mut Generators, lib: &Library) -> Result<String, String> {
    let f = property.function;
    let args = f.params.iter().map(|p| argument(p, gens)).collect::<Result<Vec<_>, _>>()?;
    let i = property.index;
    let mut out = format!("fn __prop_body{i}() {{\n");
    if let Some(pre) = &property.precondition {
        filter(&mut out, lib, pre, &args);
    }
    let passed = declare(&mut out, 'a', &args, |out, n| {
        let lead = if n > 0 { ", " } else { "" };
        let label = crate::testrun::literal(&format!("{lead}{} = ", args[n].name)).0;
        let _ = writeln!(out, "    {}({label})", lib.name("prop_text"));
    });
    let keep = if f.ret.is_some() { "let result = " } else { "" };
    // Through a function value the call takes the checked entry: the prover must
    // not judge `requires` at a call whose arguments are made up at run time.
    let _ = writeln!(out, "    let target = {}\n    {keep}target({passed})\n}}", f.name);
    let literal = |s: &str| crate::testrun::literal(s).0;
    let _ = writeln!(
        out,
        "fn __prop_test{i}() {{\n    {}({}, __prop_body{i}, {}, {})\n}}",
        lib.name("prop_run"),
        literal(property.name),
        literal(property.command),
        literal(property.replay),
    );
    Ok(out)
}
