// SPDX-License-Identifier: MPL-2.0
//! The front end: from the loaded source files to raw FIR. A build, `check`
//! and the check of changed functions only (`recheck/`) all go through `run`.

use std::path::{Path, PathBuf};

use crate::ast::{ExprId, Program};
use crate::diag::Diags;
use crate::fir::Module;
use crate::fx::HashMap;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::sema::TypeInfo;
use crate::timings::Timings;
use crate::{driver_error, Emit, Options};

pub(crate) struct Input<'a> {
    pub opts: &'a Options,
    /// the root file first
    pub files: &'a [SourceFile],
    pub world: &'a World,
    /// the root file as it was named on the command line
    pub path: &'a Path,
}

pub(crate) struct Lowered {
    pub prog: Program,
    pub info: TypeInfo,
    pub module: Module,
}

/// Why there is no FIR.
pub(crate) enum Stop {
    /// `Diags` holds the errors; the caller prints them.
    Errors,
    /// `--emit=` ended the run on purpose, or a message is printed already.
    Exit(i32),
}

type Step<T> = Result<T, Stop>;

fn stop_on_errors(dg: &Diags) -> Step<()> {
    if dg.has_errors() {
        return Err(Stop::Errors);
    }
    Ok(())
}

pub(crate) fn run(input: &Input, dg: &mut Diags, tm: &mut Timings) -> Step<Lowered> {
    let user_files = crate::userfiles::ids(input.files, input.world);
    crate::race::set_user_files(user_files.clone());
    crate::effects::set_own_files(user_files.iter().copied());
    crate::unsafety::set_user_files(user_files);
    let mut prog = crate::modules::build_program(input.files, dg).ok_or(Stop::Errors)?;
    tm.mark("lex+parse");
    add_generated_code(input, &mut prog, dg)?;
    tm.mark("comptime");
    expand(&mut prog, dg)?;
    tm.mark("mono");
    if input.opts.emit == Emit::Ast {
        stop_on_errors(dg)?;
        return Err(print_ast(&prog));
    }
    stop_on_errors(dg)?;
    if input.opts.emit == Emit::Spirv {
        crate::spirv::request();
    }
    let info = check_types(&mut prog, dg)?;
    tm.mark("sema");
    crate::contracts::prove(&mut prog, &info, dg);
    tm.mark("contracts");
    stop_on_errors(dg)?;
    if input.opts.emit == Emit::Spirv {
        let target = input.opts.output.clone().unwrap_or_else(|| input.files[0].path.with_extension("spv"));
        return Err(Stop::Exit(crate::spirv::emit(&prog, &info, &target, dg)));
    }
    let module = lower(input.opts, &prog, &info, dg)?;
    crate::effects::check(&module, dg);
    if input.opts.test_mode && crate::effects::watched_are_pure(&module) {
        crate::testcache::set_pure();
    }
    stop_on_errors(dg)?;
    Ok(Lowered { prog, info, module })
}

/// Source text that arises during the compilation: `comptime`, the test runner, the Windows seam.
fn add_generated_code(input: &Input, prog: &mut Program, dg: &mut Diags) -> Step<()> {
    run_comptime(input, prog, dg)?;
    if input.opts.test_mode && !dg.has_errors() {
        add_test_runner(input, prog, dg)?;
    }
    // ROUND WINDOWS (r33): `win_seam.rs` answers a `syscall(...)` over Win32. It goes in whenever
    // the target is Windows, because `_start` itself calls into it (standard handles, command
    // line) even in a program that never says `syscall`.
    if crate::target::windows() && !dg.has_errors() {
        append(prog, dg, "<windows seam>", &crate::win_seam::source());
        crate::win::note_baseline();
    }
    Ok(())
}

/// The `comptime { … }` blocks run BEFORE the type check (SPEC §6.4): what they write through
/// `emit_*` is appended to the program, so the type checker sees no difference to hand written
/// text. Acceptance point 6 demands that for the Unicode, Web IDL and CSS tables of a browser.
fn run_comptime(input: &Input, prog: &mut Program, dg: &mut Diags) -> Step<()> {
    let base = input.files[0].path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let generated = crate::comptime::run_blocks_out(prog, dg, &base);
    if generated.is_empty() || dg.has_errors() {
        return Ok(());
    }
    append(prog, dg, "<comptime>", &generated);
    if input.opts.emit != Emit::Comptime {
        return Ok(());
    }
    print!("{}", generated);
    stop_on_errors(dg)?;
    Err(Stop::Exit(0))
}

/// Lexes and parses generated text and appends it to the program.
fn append(prog: &mut Program, dg: &mut Diags, name: &str, text: &str) {
    let file = dg.add_file(name, text);
    // The line table has to know that file too, otherwise the code generator produces `.loc`
    // directives with a number `as` does not know ("unassigned file number").
    crate::dwarf::add_file(name);
    let toks = crate::lexer::lex_file(text, file, dg);
    // `parse_module`, not `parse`: `parse` resets every registry of this compilation (generic
    // templates and instantiations, gc classes, `str`, error sets).
    let mut extra = crate::parser::parse_module(&toks, dg, file, 0);
    // The expression ids of the addition start at 0 and have to move behind those of the program.
    let mut next = prog.expr_count;
    for f in extra.funcs.iter_mut() {
        crate::mono::renumber_block(&mut f.body, &mut next);
    }
    for c in extra.consts.iter_mut() {
        crate::mono::renumber_expr(&mut c.value, &mut next);
    }
    prog.expr_count = next;
    prog.funcs.extend(extra.funcs);
    prog.structs.extend(extra.structs);
    prog.consts.extend(extra.consts);
    prog.statics.extend(extra.statics);
}

/// ROUND 94: `--test` -- the runner becomes the entry point: the runtime half
/// (`lib/test/runner.fi`, embedded) plus one `main` that names every `#[test]` function.
fn add_test_runner(input: &Input, prog: &mut Program, dg: &mut Diags) -> Step<()> {
    let settings = &input.opts.property;
    // A program tested through its contracts keeps its own `main` out of the test binary.
    if settings.contracts {
        prog.funcs.retain(|f| f.name != "main");
    }
    if let Some(m) = prog.funcs.iter().find(|f| f.name == "main") {
        // Two entry points would be a linker error a hundred lines further down, with no mention
        // of --test.
        dg.error(
            m.span,
            "with '--test' the entry point is the test runner -- this file must not declare 'main' itself",
        );
        return Err(Stop::Errors);
    }
    // Only cases with the right signature reach the runner: the type checker reports a wrong one,
    // and a call to it would be a SECOND error about generated text the programmer never wrote.
    let request = crate::proptest::Request {
        settings,
        path: input.path,
        user_files: crate::userfiles::ids(input.files, input.world),
        limit: input.opts.test_limit,
    };
    let has_tests = !crate::testrun::tests_of(prog).is_empty();
    let plan = match crate::proptest::plan(&request, prog, dg) {
        Ok(plan) => plan,
        Err(message) => {
            driver_error!("{}", message);
            return Err(Stop::Exit(2));
        }
    };
    stop_on_errors(dg)?;
    if !has_tests && plan.cases.is_empty() && plan.skipped == 0 {
        let what = if settings.contracts { "'#[test]' function or contract" } else { "'#[test]' function" };
        driver_error!("no {} in '{}' -- nothing to run", what, input.path.display());
        return Err(Stop::Exit(2));
    }
    let names: Vec<String> = plan.cases.iter().map(|c| dg.file_name(c.span.file).to_string()).collect();
    let format = input.opts.test_format;
    let mut text = crate::testrun::harness(&plan.cases, &names, format, input.opts.test_limit, &plan.setup);
    text.push_str(&plan.source);
    append(prog, dg, "<test runner>", &text);
    crate::recheck::want_full("test purity needs the bodies of all functions");
    crate::effects::watch_tests(plan.cases.iter().map(|c| c.function.clone()).collect());
    if input.opts.stats {
        eprintln!("test: {} cases", plan.cases.len());
    }
    Ok(())
}

/// The root file alone as the canonical dumps (`--emit=ast-canon`, `types`, `layout`) see it.
/// Machine selection belongs to it because the parser of `firnc1` drops foreign functions itself.
pub(crate) fn parse_root(src: &str, dg: &mut Diags) -> Option<Program> {
    let toks = crate::lexer::lex(src, dg);
    let mut prog = crate::parser::parse(&toks, dg);
    if !dg.has_errors() {
        crate::archsel::select(&mut prog, dg);
    }
    if dg.has_errors() {
        None
    } else {
        Some(prog)
    }
}

/// Everything between the parser and the type check: machine selection, generics, default
/// arguments, lambda sugar, contracts.
fn expand(prog: &mut Program, dg: &mut Diags) -> Step<()> {
    // `#[arch(...)]` first, before anything looks at a type or a register name (archsel.rs).
    crate::archsel::select(prog, dg);
    stop_on_errors(dg)?;
    crate::mono::expand(prog, dg);
    place_arguments(prog, dg);
    // r715: lambda sugar `|x| e` -> `fn(x: T) -> R { return e }` (lambda.rs)
    if !dg.has_errors() {
        crate::lambda::apply(prog, dg);
        crate::dargs::finish(prog);
        crate::closure_escape::analyse(prog);
    }
    // r742b: generic calls and literals without type arguments that nothing inferred
    if !dg.has_errors() {
        crate::mono::check_bare_values(prog, dg);
    }
    if !dg.has_errors() {
        // Before the contracts split a function: the clause belongs to its name.
        crate::effects::prepare(prog, dg);
        crate::contracts::prepare(prog, dg);
    }
    Ok(())
}

/// r664: default and named arguments become plain positional calls (dargs/).
///
/// r705: some method calls need the receiver type for their defaults: a first type check
/// (diagnostics thrown away) records which method each call reaches, then the calls are finished.
/// A call inside the arguments of another one shows up in a later round.
fn place_arguments(prog: &mut Program, dg: &mut Diags) {
    let mut pending = crate::dargs::apply(prog, dg);
    while !pending.is_empty() && !dg.has_errors() {
        let mut scratch = Diags::probe();
        crate::impls::log_begin();
        let _ = crate::sema::check(prog, &mut scratch);
        let resolved: HashMap<ExprId, String> = crate::impls::log_take().into_iter().collect();
        let rest = crate::dargs::apply_late(prog, dg, &pending, &resolved, false);
        if rest.len() >= pending.len() {
            crate::dargs::apply_late(prog, dg, &rest, &resolved, true);
            break;
        }
        pending = rest;
    }
}

fn print_ast(prog: &Program) -> Stop {
    println!("{:#?}", prog);
    println!("\n// statement overview (line:column kind)");
    for f in &prog.funcs {
        println!("fn {}:", f.name);
        for s in &f.body.stmts {
            let sp = s.span();
            println!("  {}:{} {}", sp.line, sp.col, s.kind_name());
        }
    }
    Stop::Exit(0)
}

fn check_types(prog: &mut Program, dg: &mut Diags) -> Step<TypeInfo> {
    crate::optresolve::apply(prog, dg);
    stop_on_errors(dg)?;
    let info = crate::lazy_methods::check(prog, dg);
    stop_on_errors(dg)?;
    info.ok_or_else(|| internal("internal error in the type checker without message"))
}

fn internal(what: &str) -> Stop {
    driver_error!("{}", what);
    Stop::Exit(1)
}

/// Is only what the program reaches translated?
pub(crate) fn prunes(opts: &Options) -> bool {
    crate::prune::applicable(opts.only_object, matches!(opts.emit, Emit::Exe | Emit::Asm | Emit::Check))
}

fn lower(opts: &Options, prog: &Program, info: &TypeInfo, dg: &mut Diags) -> Step<Module> {
    let lowered = if prunes(opts) {
        crate::lower::lower_reach(prog, info, dg)
    } else {
        crate::lower::lower(prog, info, dg)
    };
    stop_on_errors(dg)?;
    let mut module = lowered.ok_or_else(|| internal("internal error during lowering without message"))?;
    crate::asyncfn::split::run(&mut module);
    Ok(module)
}
