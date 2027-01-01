// SPDX-License-Identifier: MPL-2.0
//! Minimal module system: several `.fi` files get merged into ONE program
//! and compiled into ONE binary.
//!
//! Syntax (SPEC §12):
//!   * `import path.module` — loads `path/module.<suffix>`. The search runs
//!     in this order: (1) relative to the IMPORTING file,
//!     (2) relative to the directory of the root file, (3) in `$FIRNLIB`,
//!     (4) in `<directory of the compiler binary>/../lib`
//!     (installation fallback; `firnc1` reads `/proc/self/exe` for it).
//!     The module is addressed under the last path part.
//!   * `export { a, b }` — visibility list per module. Without it everything
//!     is visible.
//!   * `module.item` — access to an element of a loaded module.
//!
//! Method: every file is parsed ON ITS OWN (own `ExprId` range, own file
//! number in the source map). After that the names of the non-root modules
//! are rewritten to `module__name` and the qualified accesses are resolved.
//! The type checker sees a single, flat program.
//!
//! LIMIT (honestly): this is whole program compilation with separate
//! namespaces, no separate object file format — there is no `.o` file per
//! module and there are no interface files.

use std::cell::RefCell;
use crate::fx::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

use crate::ast::{Block, Expr, ExprKind, Program, Stmt, TypeExpr};
use crate::config;
use crate::diag::{Diag, Diags, Span};
use crate::module_names::{self, STD_IO_ALIAS};
use crate::package;
use crate::package_world::{self, World};
use crate::lexer::{self, TokKind};
use crate::parser;

/// One source file of the compilation that got read.
pub struct SourceFile {
    pub id: u32,
    pub path: PathBuf,
    pub src: String,
    /// Dotted path of every import of this file -> the file the search
    /// loaded for it (module identity, see `module_names.rs`).
    pub imports: Vec<(String, PathBuf)>,
}

/// Builds `<base>/<part1>/<part2>....<suffix>` — the path that an
/// `import part1.part2` means inside a search directory.
fn module_path(base: &Path, parts: &[String]) -> PathBuf {
    let mut p = base.to_path_buf();
    for part in parts {
        p.push(part);
    }
    p.set_extension(config::FILE_EXT);
    // Under `--test`, `x.testing.fi` stands in for `x.fi`
    // (std/testbuild.fi). Only the test build differs, on every target.
    if TEST_BUILD.load(Ordering::Relaxed) {
        if let Some(alt) = twin(&p, TEST_TWIN) {
            return alt;
        }
    }
    // ROUND NET-REMOTE: an OS-specific twin. On the Windows target
    // `import input.backend` takes `input/backend.windows.fi` when that file
    // exists next to `backend.fi`; every other target takes `backend.fi`.
    // One import in the library, the platform choice at build time.
    if crate::target::windows() {
        if let Some(alt) = twin(&p, WINDOWS_TWIN) {
            return alt;
        }
    }
    p
}

const WINDOWS_TWIN: &str = "windows";
const TEST_TWIN: &str = "testing";

static TEST_BUILD: AtomicBool = AtomicBool::new(false);

/// Called once, before the first import is resolved.
pub(crate) fn select_test_twins(test_build: bool) {
    TEST_BUILD.store(test_build, Ordering::Relaxed);
}

/// The variant `x.<kind>.fi` of the file `x.fi`, if it exists.
fn twin(path: &Path, kind: &str) -> Option<PathBuf> {
    let mut alt = path.to_path_buf();
    alt.set_extension(format!("{kind}.{}", config::FILE_EXT));
    crate::disk::is_file(&alt).then_some(alt)
}

/// `$FIRNLIB` as search directory: set and not empty, otherwise nothing.
/// A pure function, so that the rule stays testable.
fn firnlib_path(value: Option<&str>) -> Option<PathBuf> {
    match value {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => None,
    }
}

/// Additional search directories for `import`, in this order: first
/// `$FIRNLIB`, then `<directory of the compiler binary>/../lib`
/// (installation layout `bin/firnc` + `lib/`). Both come AFTER the two
/// places that existed so far (importing file, root file), so that
/// existing resolutions stay unchanged. `firnc1` keeps the same order in
/// `bin/firnc1.fi` (`imports_collect`).
pub(crate) fn extra_search_paths() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(p) = firnlib_path(std::env::var("FIRNLIB").ok().as_deref()) {
        out.push(p);
    }
    if let Some(p) = sysroot_lib() {
        out.push(p);
    }
    out
}

/// Marker file that identifies the standard library directory.
const SYSROOT_MARKER: &str = "std/io.fi";

/// The library directory next to the running compiler (no `$FIRNLIB`).
/// Candidates, first one that holds `std/io.fi` wins:
///   `<exe dir>/../lib`        installed layout (`bin/firnc` + `lib/`)
///   `<exe dir>/../../lib`
///   `<exe dir>/../../../lib`  repository layout
///                             (`compiler/target/release/firnc` -> `lib/`)
/// If none holds the marker, the old default `<exe dir>/../lib` stays, so
/// existing resolutions do not change. `firnc1` (`exe_search_path`) keeps
/// the same order and the same spelling of the path.
pub fn sysroot_lib() -> Option<PathBuf> {
    static EXE: LazyLock<Option<PathBuf>> = LazyLock::new(|| std::env::current_exe().ok());
    sysroot_lib_in(EXE.as_ref()?.parent()?)
}

fn sysroot_lib_in(dir: &Path) -> Option<PathBuf> {
    let mut up = dir.to_path_buf();
    let mut first: Option<PathBuf> = None;
    for _ in 0..3 {
        up.push("..");
        let cand = up.join("lib");
        if crate::disk::is_file(&cand.join(SYSROOT_MARKER)) {
            return Some(cand);
        }
        if first.is_none() {
            first = Some(cand);
        }
    }
    first
}

/// What `--print-sysroot` prints: `$FIRNLIB` if set (it wins), otherwise
/// the library directory next to the compiler; `None` if there is none.
pub fn print_sysroot() -> Option<PathBuf> {
    if let Some(p) = firnlib_path(std::env::var("FIRNLIB").ok().as_deref()) {
        return Some(p);
    }
    let p = sysroot_lib()?;
    if p.join(SYSROOT_MARKER).is_file() {
        Some(p)
    } else {
        None
    }
}

/// Error of the module resolution. `Diag` is the familiar message with a
/// source excerpt; `Paket` is a fully formatted text that `firnc0` and
/// `firnc1` print CHARACTER FOR CHARACTER alike (round 48).
pub enum Error {
    Diag(Diag),
    Package(String),
}

/// One entry of the queue: the file and the place of the `import` that
/// requested it. Which package it belongs to follows from its path
/// (`World::package_of`) — not from who requested it.
struct Waiting {
    path: PathBuf,
    span: Span,
}

/// The file an `import` means, searched the same way for the build and for the editor:
/// next to the importing file, next to the root file, in the package and its
/// dependencies, then in the library directories. Answers the first spelling
/// when nothing exists.
pub(crate) fn locate_import(
    own: &Path,
    base: &Path,
    world: &World,
    my_package: Option<usize>,
    extras: &[PathBuf],
    parts: &[String],
) -> PathBuf {
    let mut p = module_path(own, parts);
    if !crate::disk::exists(&p) {
        let q = module_path(base, parts);
        if crate::disk::exists(&q) {
            p = q;
        }
    }
    // (3) and (4): the view of the package to which this file belongs.
    if !crate::disk::exists(&p) {
        if let Some(pi) = my_package {
            if let Some(q) = package_candidate(world, pi, parts) {
                p = q;
            }
        }
    }
    // (5a) the platform directory of the target inside every
    // library directory (`lib/@web/`, `lib/@linux/`, ...), before
    // the directory itself -- see `target::platform_dir`.
    if !crate::disk::exists(&p) {
        for z in extras {
            let q = module_path(&z.join(crate::target::platform_dir()), parts);
            if crate::disk::exists(&q) {
                p = q;
                break;
            }
        }
    }
    if !crate::disk::exists(&p) {
        for z in extras {
            let q = module_path(z, parts);
            if crate::disk::exists(&q) {
                p = q;
                break;
            }
        }
    }
    p
}

/// Finds the root file and all modules reachable through `import`.
/// The root file always has the number 0.
///
/// SEARCH ORDER (round 48, deterministic, first hit wins):
///   1. next to the importing file
///   2. next to the root file
///   3. in the `source` directories of the package the importing file
///      belongs to
///   4. in a `needs` dependency of that package, if the first path part is
///      its name
///   5a. in `@<platform>/` inside $FIRNLIB and the installed lib/
///       (`lib/@web/`, `lib/@linux/`, `lib/@android/`; `target::platform_dir`)
///   5. in `$FIRNLIB`
///   6. in `<directory of the compiler binary>/../lib`
///
/// Without a manifest `welt` is empty, steps 3 and 4 fall away, and the
/// resolution is character for character the one from before round 48.
pub fn resolve(root: &Path, world: &World) -> Result<Vec<SourceFile>, Error> {
    let work_dir = package_world::cwd();
    let base = root.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut out: Vec<SourceFile> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::default();
    let mut queue: Vec<Waiting> = vec![Waiting {
        path: root.to_path_buf(),
        span: Span::none(),
    }];
    // module name -> path seen first, for the conflict check.
    let mut names: HashMap<(usize, String), String> = HashMap::default();
    let mut tostr_checked = false;
    loop {
    while !queue.is_empty() {
        let entry = queue.remove(0);
        let path = entry.path;
        let span = entry.span;
        let key = crate::disk::canonical(&path);
        if !seen.insert(key) {
            continue;
        }
        let src = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return Err(Error::Diag(Diag {
                    msg: format!("cannot read '{}': {}", path.display(), e),
                    span,
                    label: "here".to_string(),
                    note: Some(format!(
                        "the search runs relative to the importing file, relative to '{}', in the sources of the project, in its dependencies, then in $FIRNLIB and in <directory of the compiler binary>/../lib",
                        if base.as_os_str().is_empty() {
                            ".".to_string()
                        } else {
                            base.display().to_string()
                        }
                    )),
                    help: None,
                }));
            }
        };
        crate::disk::read_source(&path, &src);
        let id = out.len() as u32;
        let abs_file = package_world::absolute(&path.display().to_string(), &work_dir);
        // ROUND 93: from here on the file is known under the spelling that
        // does NOT name this machine -- relative to the working directory if
        // it lies inside it. The path travels into the diagnostics, into
        // `.file`/`.debug_line` AND into the message table of the checked
        // arithmetic, which the program prints at runtime. The package
        // search hands out absolute paths for every dependency, so without
        // this line the artifact of a package build depends on where the
        // checkout sits (`ACCEPTANCE.md` item 5).
        let path = PathBuf::from(package_world::build_path(
            &path.display().to_string(),
            &work_dir,
        ));
        let my_package = if world.is_empty() {
            None
        } else {
            world.package_of(&abs_file)
        };
        // NAME CONFLICT (r1533): module names are unique per package, not
        // program wide — `module_names.rs` gives the files of two packages
        // distinct internal names. Files outside a package (libraries) and
        // builds without a manifest are not checked.
        if let Some(mp) = my_package {
            let mname = package::module_name(&abs_file);
            match names.get(&(mp, mname.clone())) {
                Some(before) if *before != abs_file => {
                    return Err(Error::Package(package_world::text_name_clash(
                        &mname, before, &abs_file,
                    )));
                }
                _ => {
                    names.insert((mp, mname), abs_file.clone());
                }
            }
        }
        // IMPORT PATH: first relative to the FILE that writes the import —
        // only after that relative to the root file.
        //
        // Formerly only the second rule held. With it no library could load
        // another one: `lib/rt/vec.fi` with `import rt` looked for `rt.fi`
        // next to the MAIN PROGRAM instead of next to itself
        // (docs/SELF_HOSTING.md §7, blocker B3).
        //
        // The fallback to the root stays, so that existing programs keep
        // running unchanged: `tests/*.fi` load `modules.mathe`, and there
        // both ways are the same one.
        let own = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let extras = extra_search_paths();
        let mut resolved: Vec<(String, PathBuf)> = Vec::new();
        for (parts, ispan) in scan_imports(&src, id) {
            let p = locate_import(&own, &base, world, my_package, &extras, &parts);
            // VISIBILITY: if the hit leads into ANOTHER package, it must be
            // a registered dependency and the module must appear in that
            // package's `public` list.
            if !world.is_empty() {
                let target = package_world::absolute(&p.display().to_string(), &work_dir);
                if let (Some(zp), Some(mp)) = (world.package_of(&target), my_package) {
                    if zp != mp {
                        if world.edge(mp, world.name(zp)) != Some(zp) {
                            return Err(Error::Package(package_world::text_no_dependency(
                                world.name(zp),
                                world.name(mp),
                                &world.packages[mp].manifestpfad,
                            )));
                        }
                        let module = package::module_name(&target);
                        if !world.packages[zp].manifest.is_public(&module) {
                            return Err(Error::Package(package_world::text_not_public(
                                &module,
                                world.name(zp),
                                &world.packages[zp].manifestpfad,
                            )));
                        }
                    }
                }
            }
            resolved.push((parts.join("."), p.clone()));
            queue.push(Waiting { path: p, span: ispan });
        }
        out.push(SourceFile { id, path, src, imports: resolved });
    }
    if tostr_checked {
        break;
    }
    tostr_checked = true;
    let mut implicit: Vec<&str> = Vec::new();
    if crate::prelude::needs_tostr(out.iter().map(|f| f.src.as_str())) {
        implicit.push("tostr");
    }
    let libraries = LibraryDirs::find();
    let user_sources = out.iter().filter(|f| !libraries.holds(&f.path)).map(|f| f.src.as_str());
    implicit.extend(crate::prelude::needed_method_modules(user_sources.clone()));
    if crate::prelude::walks_sequences(user_sources) {
        implicit.push(crate::textloop::MODULE);
    }
    let wanted = implicit.into_iter().map(|m| vec!["std".to_string(), m.to_string()]);
    for parts in wanted.chain(crate::proptest::runtime_imports(&out)) {
        if let Some(p) = std_module_path(&parts) {
            queue.push(Waiting { path: p, span: Span::none() });
        }
    }
    if queue.is_empty() {
        break;
    }
    }
    // HOOK gc: the collector runtime is pulled in automatically as soon as
    // a `gc class` appears anywhere (gc.rs, SPEC 3.5) — no `import`, no extra
    // command line option.
    // Round 49: HERE the runtime really becomes part of the program — and only
    // then must the state block appear in the assembler (codegen_x86::emit).
    if crate::gcfree::enabled() {
        crate::gcfree::scan(&out).map_err(Error::Package)?;
        if let Some(f) = nogc_runtime(&out) {
            out.push(f);
        }
        return Ok(out);
    }
    if let Some(f) = gc_runtime(&out) {
        crate::gc::runtime_remember();
        out.push(f);
    }
    Ok(out)
}

/// The directories of the compiler's libraries. Ask once and use it for every file of a program:
/// finding them anew for each of thousands of files cost a tenth of a check.
pub(crate) struct LibraryDirs(Vec<PathBuf>);

impl LibraryDirs {
    pub(crate) fn find() -> LibraryDirs {
        LibraryDirs(extra_search_paths().iter().map(|d| crate::disk::canonical(d)).collect())
    }

    pub(crate) fn holds(&self, path: &Path) -> bool {
        let file = crate::disk::canonical(path);
        self.0.iter().any(|dir| file.starts_with(dir))
    }
}

fn std_module_path(parts: &[String]) -> Option<PathBuf> {
    let extras = extra_search_paths();
    for z in &extras {
        let q = module_path(&z.join(crate::target::platform_dir()), parts);
        if crate::disk::exists(&q) {
            return Some(q);
        }
    }
    extras.iter().map(|z| module_path(z, parts)).find(|q| crate::disk::exists(q))
}

/// Steps 3 and 4 of the search: project sources, then dependencies.
/// Yields the first path that really exists.
fn package_candidate(world: &World, pi: usize, parts: &[String]) -> Option<PathBuf> {
    let p = &world.packages[pi];
    // (3) own source directories
    for q in &p.manifest.sources {
        let base = package::join(&p.root, q);
        let cand = module_path(Path::new(&base), parts);
        if crate::disk::exists(&cand) {
            return Some(cand);
        }
    }
    // (4) dependency: the FIRST path part names the package.
    let header = parts.first()?;
    let di = world.edge(pi, header)?;
    let dp = &world.packages[di];
    let rest: Vec<String> = if parts.len() > 1 {
        parts[1..].to_vec()
    } else {
        vec![header.clone()]
    };
    for q in &dp.manifest.sources {
        let base = package::join(&dp.root, q);
        let cand = module_path(Path::new(&base), &rest);
        if crate::disk::exists(&cand) {
            return Some(cand);
        }
    }
    None
}

fn nogc_runtime(files: &[SourceFile]) -> Option<SourceFile> {
    let mut needs = false;
    let mut threads = false;
    let mut has_allocerror = false;
    let mut has_thread_work = false;
    for f in files {
        let mut dg = Diags::new("<gc-search>", &f.src);
        let toks = crate::token_cache::lex_file_cached(&f.src, f.id, &mut dg);
        has_thread_work |= crate::gc::source_has_thread_work(&toks);
        needs |= crate::strtype::source_uses_str(&toks);
        threads |= crate::gcfree::source_uses_threads(&toks);
        has_allocerror |= crate::gc::source_has_allocerror(&toks);
    }
    if !needs && !threads {
        return None;
    }
    Some(SourceFile {
        id: files.len() as u32,
        path: PathBuf::from(crate::gcfree::RUNTIME_PATH),
        src: crate::gcfree::runtime_source(!has_allocerror, threads, !has_thread_work),
        imports: Vec::new(),
    })
}

/// Path of the GC runtime pulled in (the module name stays empty: its names
/// are program wide, exactly like the error set names).
pub(crate) fn gc_runtime(files: &[SourceFile]) -> Option<SourceFile> {
    let mut needs = false;
    let mut has_allocerror = false;
    // Round 47: the finalizer dispatcher counts from the root file ONLY.
    // Inside a module it would be called `module__gc_finalize` and the
    // runtime would no longer find it (see `module_name` further down).
    let mut has_finalizer = false;
    // Round 53: `GcVec`/`GcMap` join only when they show up.
    let mut needs_collections = false;
    // Round 49: the same for the thread dispatcher.
    let mut has_thread_work = false;
    for f in files {
        let mut dg = Diags::new("<gc-search>", &f.src);
        let toks = crate::token_cache::lex_file_cached(&f.src, f.id, &mut dg);
        needs |= crate::gc::source_needs_gc(&toks);
        has_allocerror |= crate::gc::source_has_allocerror(&toks);
        needs_collections |= crate::gc::source_needs_collections(&toks);
        if f.id == 0 {
            has_finalizer = crate::gc::source_has_finalizer(&toks);
            has_thread_work = crate::gc::source_has_thread_work(&toks);
        }
    }
    if !needs {
        return None;
    }
    Some(SourceFile {
        id: files.len() as u32,
        path: PathBuf::from(crate::gc::RUNTIME_PATH),
        src: crate::gc::runtime_source(
            !has_allocerror,
            !has_finalizer,
            !has_thread_work,
            needs_collections,
        ),
        imports: Vec::new(),
    })
}

/// Looks for `import a.b` declarations without parsing the file fully.
fn scan_imports(src: &str, file: u32) -> Vec<(Vec<String>, Span)> {
    let mut dg = Diags::new("<import-search>", src);
    imports_in(&crate::token_cache::lex_file_cached(src, file, &mut dg))
}

pub(crate) fn imports_in(toks: &[lexer::Token]) -> Vec<(Vec<String>, Span)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind != TokKind::KwImport {
            i += 1;
            continue;
        }
        let span = toks[i].span;
        i += 1;
        let mut parts: Vec<String> = Vec::new();
        loop {
            match toks.get(i).map(|t| &t.kind) {
                Some(TokKind::Ident(n)) => {
                    parts.push(n.clone());
                    i += 1;
                }
                _ => break,
            }
            if toks.get(i).map(|t| &t.kind) == Some(&TokKind::Dot) {
                i += 1;
            } else {
                break;
            }
        }
        if !parts.is_empty() {
            out.push((parts, span));
        }
    }
    out
}

/// Module name of a file = file name without suffix. The root file has the
/// empty module name (its names stay unchanged, `main` is called `main`).
pub(crate) fn module_name(f: &SourceFile) -> String {
    if f.id == 0 {
        return String::new();
    }
    // The GC runtime lives in the root namespace: `gc_init()` is called
    // `gc_init()` in every module, without `import` and without a prefix.
    if crate::userfiles::is_runtime(&f.path) {
        return String::new();
    }
    // `backend.windows.fi` is module `backend` (see `module_path`).
    f.path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .map(|s| without_twin_kind(&s).to_string())
        .unwrap_or_else(|| format!("m{}", f.id))
}

fn without_twin_kind(stem: &str) -> &str {
    [WINDOWS_TWIN, TEST_TWIN]
        .iter()
        .find_map(|kind| stem.strip_suffix(kind)?.strip_suffix('.'))
        .unwrap_or(stem)
}

/// **Version of the symbol naming scheme** (DESIGN_GOALS.md §4, foundation).
///
/// It appears in **every** linker symbol produced. Once the scheme changes,
/// all symbols change — then the linker reports a missing name instead of
/// silently binding two incompatible compilation states together.
pub const SYMBOL_SCHEMA: u32 = 0;

/// Reserved prefix of produced symbols. Firn identifiers cannot produce it
/// (they may contain no dot), which is why user code can never hit a
/// produced symbol by accident.
pub const SYMBOL_PREFIX: &str = "_F";

/// The entry point keeps its bare name: `_start` calls it, and that is an
/// agreement with the linker, no Firn matter.
pub const ENTRY_SYMBOL: &str = "main";

/// Linker name of an item, derived from its **internal** name.
///
/// The internal name comes about in `mangle` (root file: unchanged, module:
/// `module__name`) and is what the type checker and the IR work with. Only
/// the code generator turns it into a symbol:
///
/// ```text
/// _F0.add             item of the root file
/// _F0.helper__square item of a module
/// _F0.add.v3          with ABI version (later, #[abi_stable(3)])
/// main                the entry point, unchanged
/// ```
///
/// **Why already now?** `DESIGN_GOALS.md` §4: if Firn printed `main` and
/// `add` as bare symbols today and needed versioned ones later, that would
/// be a break for everything built already. The room for the version costs
/// nothing today and makes a stable ABI (`#[abi_stable]`) later a mere
/// extension rather than a cut. The separation *internal name* <->
/// *linker symbol* is the real gain along the way: error messages keep
/// showing the source name.
/// Generated names contain characters no source text can write: `#` in closures (`fnval.rs`),
/// `#` and `:` in instances for `Gc[T]` (`gc.rs`). The assembler does not accept them, and the
/// pruning (`codegen_x86::asm_symbols`) would end a symbol there; both become a dot.
pub(crate) fn asm_name(name: &str) -> String {
    name.replace(['#', ':'], ".")
}

pub fn symbol(interner_name: &str, abi_version: Option<u32>) -> String {
    if interner_name == ENTRY_SYMBOL {
        return interner_name.to_string();
    }
    let interner_name = asm_name(interner_name);
    match abi_version {
        Some(v) => format!("{}{}.{}.v{}", SYMBOL_PREFIX, SYMBOL_SCHEMA, interner_name, v),
        None => format!("{}{}.{}", SYMBOL_PREFIX, SYMBOL_SCHEMA, interner_name),
    }
}

/// Import aliases as the renamer sees them: the file's own imports plus the
/// reserved alias generated code uses for `std.io`.
fn renamer_aliases(imports: &HashMap<String, String>, std_io: Option<&str>) -> HashMap<String, String> {
    let mut map = imports.clone();
    if let Some(name) = std_io {
        map.insert(STD_IO_ALIAS.to_string(), name.to_string());
    }
    map
}

fn mangle(module: &str, name: &str) -> String {
    if module.is_empty() {
        name.to_string()
    } else {
        format!("{}__{}", module, name)
    }
}

/// What a module offers to the outside.
struct ModuleInfo {
    file: u32,
    name: String,
    /// all names declared in the module (functions, structs, constants)
    items: HashSet<String>,
    /// Round GAPS: the `const` names among `items` -- a bare name in a
    /// pattern that names one is the constant, not a binding.
    consts: HashSet<String>,
    /// `export` list; empty = everything visible
    exports: HashSet<String>,
    /// r742b: names of the generic function templates declared in the module
    /// (`mod.f` without type arguments as a value: the template name is global)
    generics: HashSet<String>,
}

/// Reads, parses and merges all modules into one program.
/// Reports errors through `dg`; `None` means: there were errors.
pub fn build_program(files: &[SourceFile], dg: &mut Diags) -> Option<Program> {
    let mut progs: Vec<Program> = Vec::new();
    let mut base_id = 0u32;

    // LEX ALL FILES FIRST, THEN PARSE.
    //
    // Reason: the advance search for generic templates
    // (`sema_generic::hook_prescan`) used to run per file IMMEDIATELY before
    // parsing it. The root file is parsed first — so it did not yet know
    // the templates of the modules, and `var v: Vec[i32]` with `Vec`
    // from a module failed in the parser
    // (docs/SELF_HOSTING.md §7, blocker B1).
    //
    // That is why the reset of the hooks belongs here, ONCE for the whole
    // compilation, and after that all files get scanned up front.
    parser::reset_hooks();
    let mut all: Vec<std::rc::Rc<Vec<lexer::Token>>> =
        files.iter().map(|f| crate::token_cache::lex_file_cached(&f.src, f.id, dg)).collect();
    // MODULE IDENTITY (module_names.rs): a unique internal name per file.
    let stems: Vec<String> = files.iter().map(module_name).collect();
    let libraries = LibraryDirs::find();
    let library: Vec<bool> = files.iter().map(|f| libraries.holds(&f.path)).collect();
    let names = module_names::unique_names(files, &stems, &library);
    let at_name = module_names::positions(&names);
    crate::scoped_names::apply(files, &names, &library, &mut all);
    for (f, toks) in files.iter().zip(&all) {
        crate::sema_generic::hook_prescan(toks);
        crate::arraylen::prescan(f.id, &module_name(f), toks);
    }
    for (i, f) in files.iter().enumerate() {
        let p = parser::parse_module(&all[i], dg, f.id, base_id);
        base_id = p.expr_count;
        progs.push(p);
    }
    if dg.has_errors() {
        return None;
    }
    crate::recheck::parsed();
    // HOOK profil (prof.rs, round 52): the profile stands in the FIRST file
    // (the root file); `--profile=` wins. It has to be settled here already,
    // because the `import` rule right below asks for it — the type checker
    // runs much later.
    if let Some(root) = progs.first() {
        crate::prof::define(root, None);
    }

    // HOOK profil (prof.rs, round 73): which of the parsed modules declares
    // `profile kernel` ITSELF? That declaration is what admits a `std`
    // module under the kernel profile — and because the module lands in the
    // same compilation unit, the claim gets checked by
    // `sema::check_profile` like every other line of the program.
    let declares_kernel: Vec<bool> = progs
        .iter()
        .map(|p| p.profile.as_ref().map(|(n, _)| n == "kernel").unwrap_or(false))
        .collect();

    // every import resolved to the file it loaded, not to a stem
    let import_lists: Vec<Vec<(String, String)>> = progs
        .iter()
        .map(|p| p.imports.iter().map(|i| (i.alias.clone(), i.path.join("."))).collect())
        .collect();
    let import_map = module_names::import_names(files, &names, &import_lists);
    let std_io = module_names::std_io_name(files, &names, &stems, &library);

    // Which module offers what?
    let mut infos: Vec<ModuleInfo> = Vec::new();
    for (f, p) in files.iter().zip(progs.iter()) {
        let mut items: HashSet<String> = HashSet::default();
        let consts: HashSet<String> = p.consts.iter().map(|c| c.name.clone()).collect();
        let enums = crate::sema_match::enum_names_of_file(f.id);
        for x in p.funcs.iter().filter(|x| !crate::side_decls::is_method_of(&x.name, &enums)) {
            items.insert(x.name.clone());
        }
        for x in &p.structs {
            items.insert(x.name.clone());
        }
        for x in &p.consts {
            items.insert(x.name.clone());
        }
        // ROUND 89: a `static` is an item of the module like any other, so
        // `export { COUNT }` and `mod.COUNT` work without a rule of their own.
        for x in &p.statics {
            items.insert(x.name.clone());
        }
        // HOOK alias: a type alias is an item of its module like a struct
        // (`m.Idx`, `export { Idx }`; alias.rs).
        for (n, _, _) in crate::alias::decls_of_file(f.id) {
            items.insert(n);
        }
        for imp in &p.imports {
            // HOOK profil (prof.rs, round 52/73): under the kernel profile the
            // standard library is barred, unless the module being imported
            // declares `profile kernel` itself. The check sits here because
            // only here are the inclusions of EVERY file known with their
            // position.
            let target = import_map[infos.len()].get(&imp.alias).cloned().unwrap_or_default();
            let at = at_name.get(target.as_str()).copied();
            let module_is_kernel = at.map(|i| declares_kernel[i]).unwrap_or(false);
            // r736: imports INSIDE a std module (std.io -> rt/str/num/textfmt) are not
            // reported again: the importing user line already got its one error.
            let importer_is_std = f.path.parent().and_then(|d| d.file_name()).map(|n| n == "std").unwrap_or(false);
            if !importer_is_std {
                crate::prof::hook_import(dg, &imp.path, imp.span, module_is_kernel);
            }
            let known = at.is_some();
            if !known {
                dg.error(
                    imp.span,
                    format!("module '{}' was not found", imp.path.join(".")),
                );
            }
        }
        infos.push(ModuleInfo {
            file: f.id,
            name: names[infos.len()].clone(),
            items,
            consts,
            exports: p.exports.iter().map(|(n, _)| n.clone()).collect(),
            generics: crate::sema_generic::fn_templates_the_file(f.id).into_iter().collect(),
        });
    }

    // Qualified generic calls `m.f[T](..)`: the parser resolved the template
    // by its program-wide name; here the module and its export list are
    // checked like for every other `m.item`.
    let at_file: HashMap<u32, usize> = files.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
    for u in crate::sema_generic::qual_uses() {
        let at = at_file
            .get(&u.file)
            .and_then(|&i| import_map[i].get(&u.alias))
            .and_then(|t| at_name.get(t.as_str()).copied());
        let Some(at) = at else {
            dg.error(u.span, format!("module '{}' is not imported", u.alias));
            continue;
        };
        let has = if u.is_struct {
            crate::sema_generic::file_has_struct_template(files[at].id, &u.name)
        } else {
            crate::sema_generic::file_has_fn_template(files[at].id, &u.name)
        };
        if !has {
            dg.error(
                u.span,
                format!(
                    "module '{}' has no generic {} '{}'",
                    u.alias,
                    if u.is_struct { "struct" } else { "function" },
                    u.name
                ),
            );
        } else if !infos[at].exports.is_empty() && !infos[at].exports.contains(&u.name) {
            dg.error_note(
                u.span,
                format!("'{}' is not exported by module '{}'", u.name, u.alias),
                "add the name to the 'export' list of the module",
            );
        }
    }

    let mut merged = Program::default();
    merged.profile = progs.first().and_then(|p| p.profile.clone());
    merged.expr_count = base_id;

    // HOOK alias (alias.rs): every alias of every file under its final name,
    // and the imports of every file — the renamer puts the target in where
    // an alias of ANOTHER module is used (`m.Idx`), and it has to rename that
    // target from the point of view of the module that wrote it.
    let acx = AliasCtx {
        decls: files
            .iter()
            .enumerate()
            .flat_map(|(i, f)| {
                let m = infos[i].name.clone();
                crate::alias::decls_of_file(f.id)
                    .into_iter()
                    .map(move |(n, t, sp)| (mangle(&m, &n), AliasDecl { home: i, ty: t, span: sp }))
            })
            .collect(),
        imports: progs
            .iter()
            .enumerate()
            .map(|(i, _)| import_map[i].clone())
            .collect(),
        done: RefCell::new(HashMap::default()),
        visiting: RefCell::new(HashSet::default()),
    };

    for (idx, mut p) in progs.into_iter().enumerate() {
        crate::effects::exported(&p, files[idx].id, dg);
        let mut r = Renamer {
            me: idx,
            infos: &infos,
            at_name: &at_name,
            alias: renamer_aliases(&import_map[idx], std_io.as_deref()),
            dg,
            locals: Vec::new(),
            acx: &acx,
        };
        // First rename the own declarations ...
        let m = infos[idx].name.clone();
        let enums = crate::sema_match::enum_names_of_file(files[idx].id);
        for f in p.funcs.iter_mut() {
            // METHODS OF A BASE TYPE STAY UNTOUCHED (round 50).
            // `impl Ord for i32` creates `i32__less`; the type `i32`
            // belongs to no module, so its methods do not either. If
            // that became `vec__i32__less`, `x.less(..)` would keep
            // looking for `i32__less` and find nothing — the same rule
            // as for interfaces, gc classes and generic templates.
            if crate::iface::is_base_ty_method(&f.name) || crate::side_decls::is_method_of(&f.name, &enums) {
                continue;
            }
            f.name = mangle(&m, &f.name);
        }
        for s in p.structs.iter_mut() {
            s.name = mangle(&m, &s.name);
        }
        for c in p.consts.iter_mut() {
            c.name = mangle(&m, &c.name);
        }
        for g in p.statics.iter_mut() {
            g.name = mangle(&m, &g.name);
        }
        // ... then all references in the bodies.
        for f in p.funcs.iter_mut() {
            r.func(f);
        }
        for s in p.structs.iter_mut() {
            for (_, t, _) in s.fields.iter_mut() {
                r.ty(t);
            }
        }
        // REWRITE THE GENERIC TEMPLATES OF THIS FILE too.
        //
        // They do not sit in `Program::funcs` but in
        // `sema_generic::REG` — the rewriting above therefore never reached
        // them, and a template from a module saw the names of the ROOT
        // FILE alone. Even a helper function in the same file reported
        // "unknown function" (docs/SELF_HOSTING.md §7, blocker B2).
        //
        // The NAME of the template stays untouched: the instantiation looks
        // for it later under the original name (`mono::expand_fn` through
        // `Instantiation::base`), and generic names hold program wide.
        let file_id = files[idx].id;
        for name in crate::sema_generic::fn_templates_the_file(file_id) {
            crate::sema_generic::with_fn_template(&name, |decl| r.func(decl));
        }
        for name in crate::sema_generic::struct_templates_the_file(file_id) {
            crate::sema_generic::with_struct_template(&name, |decl| {
                for (_, t, _) in decl.fields.iter_mut() {
                    r.ty(t);
                }
            });
        }
        crate::side_decls::visit_file(file_id, &mut r);
        for c in p.consts.iter_mut() {
            r.ty(&mut c.ty);
            r.expr(&mut c.value);
        }
        for g in p.statics.iter_mut() {
            r.ty(&mut g.ty);
            r.expr(&mut g.value);
        }
        merged.funcs.append(&mut p.funcs);
        merged.structs.append(&mut p.structs);
        merged.consts.append(&mut p.consts);
        merged.statics.append(&mut p.statics);
        // `comptime { … }` blocks belong to the merged program — otherwise
        // they never run (SPEC §6.4).
        merged.comptime_blocks.append(&mut p.comptime_blocks);
    }
    if dg.has_errors() {
        return None;
    }
    Some(merged)
}

/// One type alias with the module that declared it (alias.rs).
struct AliasDecl {
    home: usize,
    ty: TypeExpr,
    #[allow(dead_code)]
    span: Span,
}

/// Everything the renamer needs to expand an alias of another module.
struct AliasCtx {
    /// final name (`m__Idx`) -> declaration
    decls: HashMap<String, AliasDecl>,
    /// per file: import alias -> module name
    imports: Vec<HashMap<String, String>>,
    /// final name -> the expanded target (`None` = broken, reported)
    done: RefCell<HashMap<String, Option<TypeExpr>>>,
    /// aliases being expanded right now — a second visit is a cycle
    visiting: RefCell<HashSet<String>>,
}

/// Rewrites names in the AST of a module to their final form.
struct Renamer<'a, 'b> {
    acx: &'a AliasCtx,
    me: usize,
    infos: &'a [ModuleInfo],
    /// module_names::positions of the infos
    at_name: &'a HashMap<&'a str, usize>,
    /// alias name -> last path part (= module name of the target file)
    alias: HashMap<String, String>,
    dg: &'b mut Diags,
    locals: Vec<HashSet<String>>,
}

impl<'a, 'b> Renamer<'a, 'b> {
    fn push_scope(&mut self) {
        self.locals.push(HashSet::default());
    }
    fn pop_scope(&mut self) {
        self.locals.pop();
    }
    fn declare(&mut self, name: &str) {
        if let Some(s) = self.locals.last_mut() {
            s.insert(name.to_string());
        }
    }
    fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|s| s.contains(name))
    }

    /// Resolves a name. `is_value` tells values (which local names can cover)
    /// apart from function/type names.
    fn resolve(&mut self, name: &str, span: Span, is_value: bool) -> Option<String> {
        if let Some((m, rest)) = name.split_once('.') {
            // qualified access module.item
            let target = match self.alias.get(m) {
                Some(t) => t.clone(),
                None if m == STD_IO_ALIAS => {
                    // Generated code needs std.io, but the program never loaded it.
                    self.dg.error(span, "module 'io' is not imported".to_string());
                    return None;
                }
                None => return None,
            };
            let info = match self.at_name.get(target.as_str()).map(|&i| &self.infos[i]) {
                Some(i) => i,
                None => {
                    self.dg
                        .error(span, format!("module '{}' is not imported", m));
                    return None;
                }
            };
            let generic = info.generics.contains(rest) && !info.items.contains(rest);
            if !info.items.contains(rest) && !generic {
                crate::recheck::missed_name(info.file, rest);
                self.dg.error(
                    span,
                    format!("module '{}' has no element '{}'", m, rest),
                );
                return None;
            }
            if !info.exports.is_empty() && !info.exports.contains(rest) {
                self.dg.error_note(
                    span,
                    format!("'{}' is not exported by module '{}'", rest, m),
                    "add the name to the 'export' list of the module",
                );
                return None;
            }
            if generic {
                // r742b: the generic template keeps its program-wide name
                return Some(rest.to_string());
            }
            return Some(mangle(&info.name, rest));
        }
        if is_value && self.is_local(name) {
            return None;
        }
        let me = &self.infos[self.me];
        if me.items.contains(name) {
            return Some(mangle(&me.name, name));
        }
        crate::recheck::missed_name(me.file, name);
        None
    }

    /// Round GAPS: names of constants in a pattern get the same module
    /// qualification as everywhere else. `module.NAME` is resolved like a
    /// qualified value; a bare `NAME` that is a `const` of THIS module (and
    /// not a local) becomes a qualified constant, so that the type check
    /// finds it under its mangled name.
    fn rewrite_pattern(&mut self, p: &mut crate::match_pattern::Pattern) {
        use crate::match_pattern::Pattern;
        match p {
            Pattern::Const(name, span) => {
                if let Some(n) = self.resolve(name, *span, true) {
                    *name = n;
                }
            }
            Pattern::Bind(name, span) if !self.is_local(name) => {
                let me = &self.infos[self.me];
                if me.consts.contains(name.as_str()) {
                    *p = Pattern::Const(mangle(&me.name, name), *span);
                } else {
                    crate::recheck::missed_name(me.file, name);
                }
            }
            Pattern::Struct { name, span, .. } => {
                if let Some(n) = self.resolve(name, *span, false) {
                    // HOOK alias: a pattern may name a struct through an alias (alias.rs).
                    *name = match self.expand_alias(&n, *span) {
                        Some(TypeExpr::Named(target, _)) => target,
                        _ => n,
                    };
                }
            }
            _ => {}
        }
        for child in p.children_mut() {
            self.rewrite_pattern(child);
        }
    }

    /// Labels that a pattern binds are local to the body of the case.
    fn declare_pattern(&mut self, p: &crate::match_pattern::Pattern) {
        let mut names = Vec::new();
        p.bindings(&mut names);
        for (name, _) in names {
            self.declare(name);
        }
    }

    /// ROUND MODGEN: the type arguments of a generic instantiation get the
    /// module qualification like every other type name.
    ///
    /// The parser writes `Vec[Block]` down as `Vec__Block` and keeps the
    /// argument `Block` aside in `sema_generic::REG`. Inside a module the
    /// struct is renamed to `refdes__Block`, but the argument stayed
    /// `Block` -- so `Vec[T]` of a struct of the module's own reported
    /// "unknown type 'Block'" at instantiation, and a library could not
    /// keep a `Vec` of its own records. Here the arguments are rewritten
    /// with `ty`, and if one changed, the instantiation is recorded again
    /// under its new name (`Vec__refdes__Block`), which also keeps two
    /// modules with a struct of the same name apart.
    fn inst(&mut self, name: &str) -> Option<String> {
        let mut inst = crate::sema_generic::instantiation(name)?;
        let before: Vec<String> = inst.args.iter().map(crate::sema_generic::type_tag).collect();
        for a in inst.args.iter_mut() {
            self.ty(a);
        }
        let after: Vec<String> = inst.args.iter().map(crate::sema_generic::type_tag).collect();
        if before == after {
            crate::sema_generic::mark_kept(name);
            return None;
        }
        crate::sema_generic::mark_superseded(name);
        let mangled = crate::sema_generic::mangle(&inst.base, &inst.args);
        crate::sema_generic::record_inst(&mangled, inst);
        Some(mangled)
    }

    /// `Vec[Block].new()` and `Opt[Block]::Some(..)` are one call name each
    /// (`Vec__Block__new`, `Opt__Block::Some`): the instance in front of the
    /// member is renamed like any other use of it.
    fn inst_member(&mut self, name: &str) -> Option<String> {
        let sep = if name.contains("::") { "::" } else { crate::impls::SEP };
        let (instance, member) = name.rsplit_once(sep)?;
        let renamed = self.inst(instance)?;
        Some(format!("{}{}{}", renamed, sep, member))
    }

    /// HOOK alias (alias.rs): `mangled` is the final name of an alias ->
    /// the target, renamed as its own module sees it, with `span` at its
    /// head. `None` = not an alias.
    fn expand_alias(&mut self, mangled: &str, span: Span) -> Option<TypeExpr> {
        let acx: &'a AliasCtx = self.acx;
        let decl = acx.decls.get(mangled)?;
        let cached = acx.done.borrow().get(mangled).cloned();
        if let Some(c) = cached {
            return Some(match c {
                Some(t) => t,
                None => TypeExpr::Named(mangled.to_string(), span),
            });
        }
        if !acx.visiting.borrow_mut().insert(mangled.to_string()) {
            let short = mangled.rsplit("__").next().unwrap_or(mangled).to_string();
            self.dg.error_note(
                span,
                format!("the type alias '{}' refers to itself", short),
                "an alias is another name for a type; a cycle of aliases names no type at all",
            );
            acx.done.borrow_mut().insert(mangled.to_string(), None);
            return Some(TypeExpr::Named(mangled.to_string(), span));
        }
        let mut t = decl.ty.clone();
        {
            let mut r = Renamer {
                acx,
                me: decl.home,
                infos: self.infos,
                at_name: self.at_name,
                alias: acx.imports[decl.home].clone(),
                dg: &mut *self.dg,
                locals: Vec::new(),
            };
            r.push_scope();
            r.ty(&mut t);
        }
        acx.visiting.borrow_mut().remove(mangled);
        let out = acx.done.borrow().get(mangled).cloned();
        if let Some(None) = out {
            // a cycle through this alias was found while it was expanded
            return Some(TypeExpr::Named(mangled.to_string(), span));
        }
        acx.done.borrow_mut().insert(mangled.to_string(), Some(t.clone()));
        Some(t)
    }

    fn ty(&mut self, t: &mut TypeExpr) {
        let mut repl: Option<TypeExpr> = None;
        match t {
            TypeExpr::Named(name, span) => {
                // HOOK fehlerunionen (round 76): `E!T` leaves only the
                // placeholder `__eu#<n>` in the tree, the success type `T`
                // lies aside in `errors::REG`. Without this branch a module
                // never qualified it, and a function could not return an
                // error union over a struct of its own module
                // (`errors::pending_inner`).
                if let Some((idx, mut inner)) = crate::errors::pending_inner(name) {
                    self.ty(&mut inner);
                    crate::errors::set_pending_inner(idx, inner);
                    return;
                }
                if let Some((base, item)) = crate::assoc::split(name) {
                    // `Point::Item`: only the type in front belongs to a module
                    let mut head = TypeExpr::Named(base.to_string(), *span);
                    let item = item.to_string();
                    self.ty(&mut head);
                    if let TypeExpr::Named(base, _) = head {
                        *name = format!("{}{}{}", base, crate::assoc::PATH_SEP, item);
                    }
                    return;
                }
                if let Some(n) = self.inst(name) {
                    *name = n;
                    return;
                }
                if let Some(n) = self.resolve(name, *span, false) {
                    // HOOK alias: a name of another module that is an alias
                    // becomes its target (alias.rs).
                    match self.expand_alias(&n, *span) {
                        Some(x) => repl = Some(x),
                        None => *name = n,
                    }
                }
            }
            TypeExpr::Ptr { inner, .. } => self.ty(inner),
            TypeExpr::Array { elem, .. } => self.ty(elem),
            // Round TUPLES: every element is a type name like any other.
            TypeExpr::Tuple(elems, _) => {
                for e in elems.iter_mut() {
                    self.ty(e);
                }
            }
            // Round 58: the names in the signature of a function value get
            // qualified like every other type name.
            TypeExpr::Fn { params, ret, .. } => {
                for p in params.iter_mut() {
                    self.ty(p);
                }
                if let Some(r) = ret {
                    self.ty(r);
                }
            }
        }
        if let Some(r) = repl {
            *t = r;
        }
    }

    /// Signature and body of a function, a template or a default method.
    fn func(&mut self, f: &mut crate::ast::FnDecl) {
        self.locals.clear();
        self.push_scope();
        for prm in f.params.iter_mut() {
            self.ty(&mut prm.ty);
            if let Some(d) = prm.default.as_mut() {
                self.expr(d); // r704: a default names consts of its module
            }
            self.declare(&prm.name);
        }
        if let Some(t) = f.ret.as_mut() {
            self.ty(t);
        }
        self.block(&mut f.body);
        self.pop_scope();
    }

    fn block(&mut self, b: &mut Block) {
        self.push_scope();
        for s in b.stmts.iter_mut() {
            self.stmt(s);
        }
        self.pop_scope();
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match s {
            // `defer` is only a wrapper: its content is rewritten like every
            // other statement.
            Stmt::Defer(inner, _, _) => self.stmt(inner),
            Stmt::Let { name, ty, init, .. } => {
                if let Some(t) = ty.as_mut() {
                    self.ty(t);
                }
                self.expr(init);
                self.declare(name);
            }
            Stmt::Assign { target, value, .. }
            | Stmt::AssignOp { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            // ROUND 70: the step has no value expression.
            Stmt::Step { target, .. } => self.expr(target),
            Stmt::If { cond, then, els, .. } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = els.as_mut() {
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
                self.push_scope();
                self.declare(name);
                self.block(body);
                self.pop_scope();
            }
            Stmt::Return { value, .. } => {
                if let Some(v) = value.as_mut() {
                    self.expr(v);
                }
            }
            Stmt::Expr(e) => self.expr(e),
            Stmt::Block(b) => self.block(b),
            Stmt::Break(..) | Stmt::Continue(..) | Stmt::Error(_) => {}
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let span = e.span;
        match &mut e.kind {
            ExprKind::Named(_, v, _) => self.expr(v),
            // ROUND IFEXPR
            ExprKind::IfElse(c, a, b) => {
                self.expr(c);
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::FloatF32(_) | ExprKind::Bool(_) => {}
            // ROUND 70: the text literal carries its array literal inside.
            ExprKind::Text(_, inner) => self.expr(inner),
            // Round 58: the closure body is resolved INSIDE the enclosing
            // function — only that way does a captured name stay a local one
            // instead of being qualified into a module name.
            ExprKind::Lambda(d) => {
                self.push_scope();
                for p in d.params.iter_mut() {
                    self.ty(&mut p.ty);
                    self.declare(&p.name);
                }
                if let Some(t) = d.ret.as_mut() {
                    self.ty(t);
                }
                self.block(&mut d.body);
                self.pop_scope();
            }
            ExprKind::Ident(name) => {
                if let Some(n) = self.resolve(name, span, true) {
                    *name = n;
                }
            }
            ExprKind::Unary(_, a) => self.expr(a),
            ExprKind::Binary(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Field(b, _, _) => self.expr(b),
            ExprKind::Index(b, i) => {
                self.expr(b);
                self.expr(i);
            }
            ExprKind::Call(name, args, nspan) => {
                // HOOK types: the body blocks of a `match` sit in the registry
                // of `sema_match`, not in the AST. Without this branch the
                // names in them would stay unrewritten — `match` inside an
                // imported module would be unusable.
                if let Some(idx) = name
                    .strip_prefix(crate::sema_match::MATCH_PREFIX)
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    if let Some(mut info) = crate::sema_match::take_match(idx) {
                        self.expr(&mut info.subject);
                        // the guard leads the arm body, so it is rewritten with it
                        for arm in info.arms.iter_mut() {
                            self.push_scope();
                            self.rewrite_pattern(&mut arm.pat);
                            self.declare_pattern(&arm.pat);
                            self.block(&mut arm.body);
                            self.pop_scope();
                        }
                        crate::sema_match::put_match(idx, info);
                    }
                    return;
                }
                if let Some(n) = crate::sizeof::requalify(name, *nspan, |t| self.ty(t)) {
                    *name = n;
                } else if let Some(n) = self.inst(name).or_else(|| self.inst_member(name)) {
                    *name = n;
                } else if let Some(n) = self.resolve(name, *nspan, false) {
                    *name = n;
                }
                for a in args.iter_mut() {
                    self.expr(a);
                }
            }
            ExprKind::Syscall(args) => {
                for a in args.iter_mut() {
                    self.expr(a);
                }
            }
            ExprKind::Cast(a, t) => {
                self.expr(a);
                self.ty(t);
            }
            ExprKind::StructLit(name, fields, nspan) => {
                if let Some(n) = self.inst(name) {
                    *name = n;
                } else if let Some(n) = self.resolve(name, *nspan, false) {
                    // HOOK alias: `m.P { .. }` where `P` is an alias for a
                    // struct builds that struct (alias.rs).
                    match self.expand_alias(&n, *nspan) {
                        Some(TypeExpr::Named(target, _)) => *name = target,
                        Some(_) => {
                            self.dg.error_note(
                                *nspan,
                                format!("the type alias '{}' does not name a struct", name),
                                "only an alias for a struct can build one with `Name { field: value }`",
                            );
                            *name = n;
                        }
                        None => *name = n,
                    }
                }
                for (_, v, _) in fields.iter_mut() {
                    self.expr(v);
                }
            }
            ExprKind::ArrayLit(els) => {
                for x in els.iter_mut() {
                    self.expr(x);
                }
            }
            ExprKind::ArrayRepeat(v, n) => {
                self.expr(v);
                self.expr(n);
            }
        }
    }
}

impl crate::side_decls::DeclVisitor for Renamer<'_, '_> {
    fn ty(&mut self, t: &mut TypeExpr) {
        Renamer::ty(self, t);
    }
    fn func(&mut self, decl: &mut crate::ast::FnDecl) {
        Renamer::func(self, decl);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn twin_kinds_are_not_part_of_the_module_name() {
        assert_eq!(super::without_twin_kind("backend.windows"), "backend");
        assert_eq!(super::without_twin_kind("testbuild.testing"), "testbuild");
        assert_eq!(super::without_twin_kind("unittesting"), "unittesting");
    }

    use super::*;

    #[test]
    fn imports_become_found() {
        let src = "import std.io\nimport helper\nfn main() -> i32 { return 0 }\n";
        let found = scan_imports(src, 0);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, vec!["std".to_string(), "io".to_string()]);
        assert_eq!(found[1].0, vec!["helper".to_string()]);
    }

    #[test]
    fn search_paths_and_module_path() {
        // module_path: parts become <base>/a/b.fi.
        assert_eq!(
            module_path(Path::new("x"), &["std".to_string(), "math".to_string()]),
            PathBuf::from("x/std/math.fi")
        );
        // FIRNLIB: empty or unset means "no additional path".
        assert_eq!(firnlib_path(None), None);
        assert_eq!(firnlib_path(Some("")), None);
        assert_eq!(
            firnlib_path(Some("/opt/firn/lib")),
            Some(PathBuf::from("/opt/firn/lib"))
        );
    }

    #[test]
    fn names_become_per_module_different() {
        assert_eq!(mangle("", "main"), "main");
        assert_eq!(mangle("helper", "square"), "helper__square");
        assert_eq!(mangle("", "square"), "square");
        // Linker symbols: reserved prefix + scheme version (DESIGN_GOALS 4)
        assert_eq!(symbol("square", None), "_F0.square");
        assert_eq!(symbol("helper__square", None), "_F0.helper__square");
        // The room for the ABI version is there.
        assert_eq!(symbol("helper__square", Some(3)), "_F0.helper__square.v3");
        // The entry point keeps its bare name.
        assert_eq!(symbol("main", None), "main");
        // User code cannot produce the prefix: identifiers have no dots.
        assert!(symbol("a", None).starts_with(SYMBOL_PREFIX));
    }
}
