// SPDX-License-Identifier: MPL-2.0
//! Turns the `#[test]` functions (and, asked for, the functions with contracts)
//! into the cases of the test runner plus the Firn text behind them.

use std::collections::HashSet;
use std::path::Path;

use super::generators::Generators;
use super::harness::{self, Property};
use super::library::Library;
use super::{contracts, Settings};
use crate::ast::{FnDecl, Program};
use crate::diag::Diags;
use crate::testrun::Case;

pub(crate) struct Request<'a> {
    pub settings: &'a Settings,
    /// the root file as it was named on the command line
    pub path: &'a Path,
    pub user_files: HashSet<u32>,
    pub limit: u32,
}

#[derive(Default)]
pub(crate) struct Plan {
    /// one per test, in declaration order, contract tests behind them
    pub cases: Vec<Case>,
    /// declarations for the generated runner
    pub source: String,
    /// statements of its `main` before the first case
    pub setup: String,
    /// functions with contracts that were named and left out
    pub skipped: usize,
}

fn command(request: &Request) -> String {
    let flag = if request.settings.contracts { "--test-contracts" } else { "--test" };
    let path = request.path.display().to_string();
    if path.contains(' ') {
        format!("firnc {flag} '{path}'")
    } else {
        format!("firnc {flag} {path}")
    }
}

fn plain(f: &FnDecl) -> Case {
    Case { name: f.name.clone(), function: f.name.clone(), span: f.span }
}

/// Never silent: every function left out is named with its place.
fn skip(plan: &mut Plan, dg: &Diags, f: &FnDecl, why: &str) {
    let place = format!("{}:{}", dg.file_name(f.span.file), f.span.line);
    eprintln!("contract test: skipped '{}' ({place}): {why}", f.name);
    plan.skipped += 1;
}

fn skip_without_fork(f: &FnDecl) {
    eprintln!("property test: skipped '{}': it needs fork, this target has none", f.name);
}

struct Builder<'a> {
    request: &'a Request<'a>,
    lib: &'a Library,
    gens: Generators<'a>,
    command: String,
    plan: Plan,
}

impl Builder<'_> {
    /// Appends the case of `f`; `Err` says why its inputs cannot be generated.
    fn property(&mut self, prog: &mut Program, f: &FnDecl) -> Result<(), String> {
        let replay = match &self.request.settings.replay {
            Some((name, choices)) if *name == f.name => format!("={choices}"),
            _ => String::new(),
        };
        let index = self.plan.cases.len();
        let property = Property {
            index,
            name: &f.name,
            function: f,
            precondition: contracts::precondition(prog, f),
            command: &self.command,
            replay: &replay,
        };
        let before = self.gens.snapshot();
        match harness::write(&property, &mut self.gens, self.lib) {
            Ok(text) => self.plan.source.push_str(&text),
            Err(why) => {
                self.gens.rollback(before);
                return Err(why);
            }
        }
        self.plan.cases.push(Case { name: f.name.clone(), function: format!("__prop_test{index}"), span: f.span });
        Ok(())
    }
}

/// Is `f` wanted, given that a replay runs one property only?
fn selected(request: &Request, f: &FnDecl) -> bool {
    request.settings.replay.as_ref().is_none_or(|(name, _)| *name == f.name)
}

fn add_tests(b: &mut Builder, prog: &mut Program, tests: &[FnDecl], dg: &mut Diags) {
    for f in tests {
        if f.params.is_empty() {
            if b.request.settings.replay.is_none() {
                b.plan.cases.push(plain(f));
            }
        } else if crate::target::windows() {
            skip_without_fork(f);
        } else if selected(b.request, f) {
            if let Err(why) = b.property(prog, f) {
                dg.error(f.span, format!("property test '{}': {why}", f.name));
            }
        }
    }
}

fn add_contracts(b: &mut Builder, prog: &mut Program, dg: &Diags) {
    let found = contracts::candidates(prog, &b.request.user_files);
    let pure = crate::contracts::pure_without_clauses(prog);
    for f in contracts::generic_candidates(&b.request.user_files) {
        skip(&mut b.plan, dg, &f, "is generic");
    }
    for f in found.iter().filter(|f| selected(b.request, f)) {
        if crate::target::windows() {
            skip(&mut b.plan, dg, f, "needs fork, this target has none");
        } else if let Some(why) = contracts::reason_to_skip(f, &pure) {
            skip(&mut b.plan, dg, f, why);
        } else if let Err(why) = b.property(prog, f) {
            skip(&mut b.plan, dg, f, &why);
        }
    }
}

/// Only plain tests: nothing of the property runtime is needed or loaded.
fn plain_only(request: &Request, tests: &[FnDecl]) -> bool {
    !request.settings.contracts && request.settings.replay.is_none() && tests.iter().all(|f| f.params.is_empty())
}

/// The cases of this test binary. Errors land in `dg` or in the message.
pub(crate) fn plan(request: &Request, prog: &mut Program, dg: &mut Diags) -> Result<Plan, String> {
    let callable = |f: &&FnDecl| f.ret.is_none() && f.foreign().is_none();
    let tests: Vec<FnDecl> = crate::testrun::tests_of(prog).into_iter().filter(callable).cloned().collect();
    if plain_only(request, &tests) || (crate::target::windows() && !request.settings.contracts) {
        let cases = tests.iter().filter(|f| f.params.is_empty()).map(plain).collect();
        for f in tests.iter().filter(|f| !f.params.is_empty()) {
            skip_without_fork(f);
        }
        return Ok(Plan { cases, ..Plan::default() });
    }
    let lib = Library::find(prog, &request.user_files)?;
    let s = request.settings;
    let setup = format!("    {}({}, {}, {})\n", lib.name("prop_config"), s.seed, s.cases, request.limit);
    // a copy: preconditions are appended to the program while generators are written
    let structs = prog.structs.clone();
    let mut b = Builder {
        request,
        lib: &lib,
        gens: Generators::new(&structs, &lib),
        command: command(request),
        plan: Plan { setup, ..Plan::default() },
    };
    add_tests(&mut b, prog, &tests, dg);
    if request.settings.contracts {
        add_contracts(&mut b, prog, dg);
    }
    if let (Some((name, _)), true) = (&request.settings.replay, b.plan.cases.is_empty()) {
        return Err(format!("'--test-replay': there is no property called '{name}' in '{}'", request.path.display()));
    }
    let generators = b.gens.source();
    b.plan.source.push_str(&generators);
    Ok(b.plan)
}
