// SPDX-License-Identifier: MPL-2.0
//! Driver of the stage 0 compiler: command line, pipeline, assembling/linking.
//!
//! Pipeline: source -> lexer -> parser -> AST -> type checker -> FIR -> optimizer
//!           -> x86_64 assembler -> `as` -> `ld` -> executable file.
//! `as` and `ld` get used EXCLUSIVELY as assembler/linker.

mod abi;
mod codes;
mod diag_edits;
mod diag_json;
use codes::driver_error;
mod assoc;
mod asyncfn;
mod autoderef;
mod match_cover;
mod match_check;
mod loop_label;
mod match_leave;
mod pattern_stmt;
mod match_parse;
mod match_pattern;
mod match_seq;
mod match_shape;
mod localfn;
mod privacy;
mod darwin;
mod layout_attrs;
mod fx;
mod parcodegen;
mod parfn;
mod pgo;
mod blockorder;
mod derive;
mod alias;
mod alias_generic;
mod archsel;
mod ast;
mod ast_canon;
mod layout_canon;
mod atomic;
mod fsqrt;
mod fbits;
mod fnaddr;
mod constcheck;
mod operators;
mod tuple_sugar;
mod typecall;
mod value_eq;
mod ptrarith;
mod scalephi;
mod wrapbr;
mod wrapcast;
mod include;
mod thread;
mod thread_closure;
mod race;
mod guard;
mod testrun;
mod textloop;
mod attrs;
mod cmpfacts;
mod codegen_a64;
mod codegen_switch;
mod codegen_wasm;
mod codegen_x86;
mod x86enc;
mod asm_intern;
mod asm_uleb;
mod asm_x86;
mod a64checked;
mod a64fold;
mod a64layout;
mod a64moves;
mod a64text;
mod a64saves;
mod a64enc;
mod asm_a64;
mod asm_dwarf;
mod elfobj;
mod comptime;
mod comptime_value;
mod constfn;
mod env;
mod brand;
mod brand_compat;
mod config;
mod checkmode;
mod stackguard;
mod ct;
mod diag;
mod hints;
mod holes;
mod deprecation;
mod dwarf;
mod dwarf_info;
mod lsp;
mod lsp_alias;
mod lsp_check;
mod lsp_complete;
mod lsp_cursor;
mod lsp_fixes;
mod lsp_infer;
mod lsp_members;
mod lsp_modules;
mod lsp_outline;
mod lsp_parse;
mod lsp_symbols;
mod coalesce;
mod opexpand;
mod optresolve;
mod struct_lit;
mod temp_ref;
mod struct_infer;
mod errors;
mod extfn;
mod threading;
mod fir;
mod fnval;
mod refparam;
mod fpool;
mod gc;
mod gcfree;
mod gc_names;
mod ifexpr;
mod matchexpr;
mod sema_matchexpr;
mod lower_matchexpr;
mod gc_lower;
mod gc_ext;
mod iface;
mod iface_default;
mod iface_generic;
mod iface_instances;
mod impl_generic;
mod impls;
mod core;
mod inline;
mod inline_sites;
mod inline_heat;
mod inline_once;
mod inline_tier;
mod layout;
mod lexer;
mod token_cache;
mod licm;
mod tailrec;
mod guardsplit;
mod phi;
mod phi_exit;
mod lower;
mod own;
mod lower_errors;
mod lower_ifexpr;
mod lower_match;
mod generated_span;
mod modules;
mod module_names;
mod scoped_names;
mod side_decls;
mod mono;
mod monotone;
mod mono_match;
mod mem2reg;
mod heapstat;
mod heaptrim;
mod memcpy_idiom;
mod switchform;
mod memset;
mod divnonneg;
mod retsink;
mod fpomit;
mod zextflow;
mod bitrange;
mod const_param;
mod constbound;
mod loadsink;
mod loopentry;
mod loopver;
mod phisink;
mod phitwin;
mod divrem;
mod gtaken;
mod loadcse;
mod loadpre;
mod storemerge;
mod sroa;
mod unroll;
mod vectorize;
mod vectorize_alias;
mod vectorize_build;
mod vectorize_emit;
mod vectorize_guard;
mod vectorize_ops;
mod vec2reg;
mod vec2reg_single;
mod ivsr;
mod addrcopy;
mod addrsink;
mod escape;
mod escape_solve;
mod foreach;
mod forloop;
mod collsugar;
mod arraylen;
mod dargs;
mod generic_method;
mod callback_arg;
mod capture;
mod closure_escape;
mod closure_spec;
mod lambda;
mod lazy_methods;
mod fmtstr;
mod csalias;
mod csalias_receiver;
mod csalias_statics;
mod csalias_table;
mod import_alias;
mod method_modules;
mod parse_checked;
mod std_modules;
mod stdimport;
mod moves;
mod mutrecv;
mod moveonly;
mod borrowcheck;
mod contracts;
mod borrowmode;
mod sendcheck;
mod sendraw;
mod gcraw;
mod nogc;
mod prelude;
mod prelude_format;
mod variadic;
mod prune;
mod opt;
mod opt_late;
mod panic_rt;
mod panic_rt_a64;
mod panic_stack;
mod panic_table;
mod lock;
mod longstr;
mod edition;
mod package;
mod package_pin;
mod package_world;
mod printany;
mod prof;
mod parser;
mod pe_image;
mod regalloc;
mod regalloc_a64;
mod sema;
mod simd;
mod simd_a64;
mod sizeof;
mod split;
mod in_scan;
mod membership;
mod static_init;
mod statics;
mod generic_enum;
mod sema_generic;
mod sema_match;
mod peephole;
mod superopt;
mod rotate;
mod rotl;
mod tripbound;
mod truncmask;
mod ifconv;
mod bitsel;
mod bswapload;
mod buildcache;
mod check;
mod cacheextras;
mod fncache;
mod cachemanifest;
mod keyhash;
mod objcache;
mod chainsink;
mod idxreuse;
mod idxsink;
mod unsafety;
mod unsafe_sites;
mod userfiles;
mod usecount;
mod promote;
mod rangecheck;
mod region;
mod negidx;
mod flagreuse;
mod noalias;
mod nonneg;
mod signver;
mod charlit;
mod chartype;
mod strings;
mod strtype;
mod fmtspec;
mod syscalls;
mod target;
mod types;
mod wasm_cfg;
mod wasm_enc;
mod wasm_locals;
mod wasm_outline;
mod wasm_rt;
mod wasm_threads;
mod so_thunk;
mod win;
mod win_seam;

use std::path::{Path, PathBuf};
use std::time::Instant;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Emit {
    Exe,
    Asm,
    Tokens,
    AstCanon,
    LayoutCanon,
    TypesCanon,
    Ast,
    /// FIR after lowering (unoptimized)
    FirRaw,
    /// FIR after the optimizer
    FirOpt,
    /// print the source text produced by `comptime` only
    Comptime,
    /// `check`: the front end of a build, no output
    Check,
}

struct Options {
    /// Source file; dropped with `--package`.
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    /// `--package <dir>`: compile the project by way of its manifest.
    package: Option<String>,
    /// `--package-info <dir>`: read the manifest and report.
    package_info: Option<String>,
    /// ROUND 93: `--lock` writes `firn.lock`, `--locked` demands that it
    /// fits. Both only together with `--package`.
    lock: bool,
    locked: bool,
    emit: Emit,
    optimize: bool,
    keep_asm: bool,
    stats: bool,
    /// Build level and passes switched off one by one (DESIGN_GOALS.md §5)
    optcfg: opt::OptConfig,
    /// `-c` / `--object`: only assemble, do NOT link (round 52).
    /// Always on under the `kernel` profile anyway (SPEC §2: target is ELF object code).
    only_object: bool,
    /// `--shared`: `--pic -c` plus the `ld -shared` step, one command for a
    /// C-ABI shared object (x86-64 Linux). Exports = the `#[export_c]` functions.
    shared: bool,
    /// `--header=<file>`: write the C header of the `#[export_c]` functions.
    header: Option<String>,
    /// `--def=<file>`: write a module-definition file (`LIBRARY` + `EXPORTS`) of the `#[export_c]` functions; with
    /// `dlltool -d x.def -l x.lib` (or MSVC `lib /def:x.def`) it becomes the import library of a Windows DLL.
    def_file: Option<String>,
    /// **ROUND 82** — `--timings`: wall clock per phase to stderr.
    timings: bool,
    /// `--deps-out=<file>`: after the modules are resolved, write the
    /// absolute path of every source file read (root first), one per line.
    /// Used by `tools/script_port/firn-run` for its cache key.
    deps_out: Option<String>,
    /// **ROUND 94** — `--test`: the entry point of the binary is the test
    /// runner, not the program's own `main` (`testrun.rs`).
    test_mode: bool,
    /// Output format of the runner: JSON (default) or TAP.
    test_format: testrun::Format,
    /// Time limit per case in seconds; 0 = none.
    test_limit: u32,
    /// `--no-run`: build the test binary, do not start it.
    no_run: bool,
    no_cache: bool,
    /// **ROUND FIRN-ENV** — `--env-allow=<prefix>`: which environment
    /// variables `__env_or`/`__env_has` may read. Adds to the default
    /// prefix `FIRN_`; may be given several times and may carry a comma
    /// separated list (env.rs).
    env_allow: Vec<String>,
    /// `--env-log`: print every variable read at build time, with its value.
    env_log: bool,
    /// `--wasm-threads[=auto|on|off]` and `--wasm-max-memory=<MiB>`
    wasm_threads: wasm_threads::ThreadsMode,
    wasm_max_memory_pages: u32,
}

/// **ROUND 82** — the wall clock per compiler phase (`--timings`).
///
/// The round asked where the time of the self compile goes. `perf` answers a
/// different question (which instruction), is not installed everywhere, and
/// needs permissions that a container does not always have. The question here
/// is about the PIPELINE, and one `Instant` per phase answers it exactly,
/// costs nothing and needs no tool.
///
/// The output goes to stderr, sorted by cost, so that
/// `tools/bench82/run.sh` can grep it and a regression limit can hang on it.
#[global_allocator]
static HEAP: heapstat::Counting = heapstat::Counting;

struct Timings {
    on: bool,
    start: Instant,
    last: Instant,
    rows: Vec<(&'static str, f64)>,
    heap: Vec<(&'static str, usize, usize)>,
}

impl Timings {
    fn new(on: bool) -> Timings {
        let now = Instant::now();
        if on {
            heapstat::enable();
        }
        Timings { on, start: now, last: now, rows: Vec::new(), heap: Vec::new() }
    }
    /// Closes the phase that has just run. Several passes through the same
    /// name add up — that is what makes `as`/`ld` comparable with the rest.
    fn mark(&mut self, what: &'static str) {
        if !self.on {
            return;
        }
        let now = Instant::now();
        let ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        self.heap.push((what, heapstat::live(), heapstat::take_peak()));
        match self.rows.iter_mut().find(|r| r.0 == what) {
            Some(r) => r.1 += ms,
            None => self.rows.push((what, ms)),
        }
    }
    fn print(&self) {
        if !self.on {
            return;
        }
        let total = self.start.elapsed().as_secs_f64() * 1000.0;
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        eprintln!("phase timings (milliseconds, sorted by cost)");
        for (name, ms) in &rows {
            eprintln!("  {:<18} {:9.1} ms  {:5.1} %", name, ms, ms / total * 100.0);
        }
        eprintln!("total {:.1} ms", total);
        eprintln!("heap after each phase (MB live / MB peak inside the phase)");
        for (name, live, peak) in &self.heap {
            eprintln!("  {:<18} {:8.1} {:8.1}", name, *live as f64 / 1048576.0, *peak as f64 / 1048576.0);
        }
    }
}

fn usage() -> String {
    let c = config::compiler_name();
    format!(
        "{name} {ver} — compiler for {lang} (.{ext})\n\
         \n\
         Usage: {c} [OPTIONS] file.{ext}\n       \
                {c} check [OPTIONS] file.{ext}...   (errors only, no output)\n\
         \n\
         Options:\n  \
         -o <path>          output file (default: input name without extension)\n  \
         --package <dir>      compile the project from <dir>/{pkg}\n  \
         --package-info <dir> read the manifest of <dir> and report\n  \
         --lock             write <dir>/{lock} (only with --package)\n  \
         --locked           build only if {lock} fits (only with --package)\n  \
         --emit=exe         produce an executable (default, calls as/ld)\n  \
         --emit=asm         write x86_64 assembler to the output\n  \
         --emit=fir         FIR text form (after optimization, if active)\n  \
         --emit=fir-raw     FIR right after lowering, without optimization\n  \
         --emit=fir-opt     FIR after the optimizer\n  \
         --emit=comptime    only the source text produced by comptime\n  \
         --emit=tokens      token stream (troubleshooting)\n  \
         --emit=ast-canon   AST in canonical, language neutral form\n  \
         --emit=layout      memory layout and calling convention (canonical)\n  \
         --emit=types       AST with the type at every expression (canonical)\n  \
         --emit=ast         AST as debug text (troubleshooting)\n  \
         --lsp              language server over standard input/output\n  \
         --diag=text|json   diagnostics as text (default) or one JSON object per line\n  \
         -c, --object       only assemble: ELF object file, no ld\n  \
         --profile=<name>   kernel | app (SPEC 2), forces the profile\n  \
         --target=<name>    x86_64-linux (default) | aarch64-linux (round 80)\n  \
                              | wasm32-browser (a .wasm module, round WASM)\n  \
                              | x86_64-windows (a PE/COFF .exe, round WINDOWS)\n  \
                              | x86_64-none | aarch64-none (freestanding:\n  \
                              no operating system, ELF object, no syscall)\n  \
                              | aarch64-macos | x86_64-macos (Mach-O via clang + ld64.lld)\n  \
                              | x86_64-android | aarch64-android (with --pic -c,\n  \
                                packed by tools/android/build.sh)\n  \
         --win-subsystem=<s> console (default) | windows (no console window)\n  \
         --wasm-threads[=m] auto (default) | on | off (shared memory + 0xFE atomics)\n  \
         --wasm-max-memory=N max shared linear memory in MiB (default 1024, 1..4096)\n  \
         --pic              position independent (shared library, round MOBIL)\n  \
         --shared           C-ABI shared object in ONE step (x86-64 Linux): --pic -c + ld -shared,\n  \
                            exports = the #[export_c] functions; -o lib.so\n  \
         --header=<file>    write the C header (.h) of the #[export_c] functions\n  \
         --def=<file>       write a .def (LIBRARY/EXPORTS) of the #[export_c] functions (dlltool -> .lib)\n  \
         --cpu=<level>      baseline (default, SSE2) | avx (three operand form)\n  \
         --no-opt           switch off the optimizer (= --opt-level=dev)\n  \
         --opt-level=<lvl>  dev | dev-fast | release-safe | release-fast\n  \
         --unsafe=<m>       off | warn | error (raw pointer deref/cast outside 'unsafe'; default: error for the program's own files)\n  \
         --unsafe-scope=<p> enforce --unsafe only in files whose path contains <p> (repeatable; default: all files)\n  \
         --edition=<year>   language edition (default: the newest; unknown ones are refused)\n  \
         --ownership=<m>    off | on | check | strict (automatic ownership, default on; off = kill switch)\n  \
         --no-prelude       do not add the implicit imports (to_str, parse., format., chars., print, println)\n  \
         --no-gc            ownership-only mode: no collector runtime; gc class, Gc[T], GcWeak[T], gc fn, GcVec/GcMap are errors; requires --ownership=strict\n  \
         --moves=<m>        off | vec (Vec and structs holding a Vec are move-only: use after move is an error; default vec)\n  \
         --borrow=<m>       off | on | strict (on: exclusivity of inout across statements, no raw pointer into a reference target, no view after its owner was freed, grown or moved; strict adds: no local address to opaque callees; default strict)\n  \
         --send-check=<m>   off | on (values holding Gc[T] or RefCount[T] cannot be handed to threads, jobs, pools or channels; default on)\n  \
         --race=<m>         off | warn | error: a 'static mut' shared between threads without a lock (default warn, own files only)\n  \
         --gc-runtime=<p>   default | certus (Certus collector rounds: perm realm, step hook, chunk arena, parallel mark)\n  \
         --gc-cards         card-mark checks in the write barrier (implies --gc-runtime=certus)\n  \
                              (\'dev-fast\' = only debug preserving passes)\n  \
         --no-pass=<name>   switch off a single optimization pass\n  \
         --list-passes      print the pass register with its labels\n  \
         --list-attrs       print the known attributes and their state\n  \
         --env-allow=<pre>  permit build time environment variables with this\n  \
                              prefix (__env_or/__env_has; default: {envp})\n  \
         --env-log          print which environment variables were read\n  \
         --strlit=<lit>     decode a string literal (\"..\", b\"..\", u\"..\")\n  \
         --stats            print the size of the FIR (instructions/blocks)\n  \
         --timings          wall clock per compiler phase (ROUND 82)\n  \
         --deps-out=<file>  write the paths of all source files read (one per line)\n  \
         --test             build and RUN the test cases (#[test], ROUND 94)\n  \
         --format=json|tap  report of --test (default: json)\n  \
         --test-limit=<s>   time limit per case in seconds (default 30, 0 = none)\n  \
         --no-run           with --test: only build, do not run\n  \
         --keep-asm         keep the generated .s file\n  \
         --asm-intern       assemble with the built-in encoder (default for x86_64-linux)\n  \
         --asm-as           assemble with the system `as` (or set {use_as}=1)\n  \
         --version          print the version\n  \
         --print-sysroot    print the standard library directory (${lib} wins) and exit\n  \
         -h, --help         this help\n",
        name = c,
        c = c,
        ver = config::VERSION,
        lang = config::LANG_NAME,
        pkg = brand::PACKAGE_FILE,
        lock = brand::LOCK_FILE,
        envp = brand::ENV_ALLOW,
        use_as = brand::USE_AS_ENV,
        lib = brand::SYSROOT_ENV,
        ext = config::FILE_EXT
    )
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut package: Option<String> = None;
    let mut package_info: Option<String> = None;
    let mut lock_write = false;
    let mut lock_check = false;
    let mut emit = Emit::Exe;
    let mut optimize = true;
    let mut keep_asm = false;
    let mut stats = false;
    let mut optcfg = opt::OptConfig::default();
    let mut only_object = false;
    let mut shared = false;
    let mut header: Option<String> = None;
    let mut def_file: Option<String> = None;
    let mut timings = false;
    let mut deps_out: Option<String> = None;
    let mut test_mode = false;
    let mut test_format = testrun::Format::Json;
    let mut test_limit: u32 = 30;
    let mut no_run = false;
    let mut no_cache = false;
    let mut env_allow: Vec<String> = Vec::new();
    let mut env_log = false;
    let mut wasm_threads = wasm_threads::ThreadsMode::Auto;
    let mut wasm_max_memory_pages = wasm_threads::DEFAULT_MAX_MEMORY_PAGES;
    own::apply_env()?;
    gc_ext::apply_env()?;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                std::process::exit(0);
            }
            "--version" => {
                println!("{} {}", config::compiler_name(), config::VERSION);
                std::process::exit(0);
            }
            "--print-sysroot" => {
                // The standard library directory this compiler would use
                // ($FIRNLIB wins); exit 1 and no output if there is none.
                match modules::print_sysroot() {
                    Some(p) => {
                        println!("{}", p.display());
                        std::process::exit(0);
                    }
                    None => std::process::exit(1),
                }
            }
            "--no-opt" => {
                optimize = false;
                optcfg.level = opt::Level::Dev;
            }
            "--list-passes" => {
                print!("{}", opt::passes_text());
                std::process::exit(0);
            }
            "--list-attrs" => {
                print!("{}", attrs::attrs_text());
                std::process::exit(0);
            }
            "--gc-cards" => gc_ext::set_cards(true),
            _ if a.starts_with("--gc-runtime=") => {
                let v = &a["--gc-runtime=".len()..];
                match gc_ext::parse(v) {
                    Some(p) => gc_ext::set_profile(p),
                    None => return Err(format!("unknown gc runtime '{}' (allowed: {})", v, gc_ext::ALLOWED)),
                }
            }
            _ if a.starts_with("--profile-") && pgo::parse_arg(a).is_some() => {
                if let Some(Err(e)) = pgo::parse_arg(a) {
                    return Err(e);
                }
            }
            _ if a.starts_with("--diag=") => diag_json::set_format(&a["--diag=".len()..])?,
            "--no-prelude" => prelude::disable(),
            "--no-gc" => {
                if own::explicit() && own::mode() != own::Mode::Strict {
                    return Err(gcfree::ownership_error());
                }
                gcfree::set_enabled(true);
                own::set_mode(own::Mode::Strict);
            }
            _ if a.starts_with("--unsafe-scope=") => {
                unsafety::add_scope(&a["--unsafe-scope=".len()..]);
            }
            _ if a.starts_with("--unsafe=") => {
                let v = &a["--unsafe=".len()..];
                match unsafety::parse(v) {
                    Some(m) => unsafety::set_mode(m),
                    None => return Err(format!("unknown unsafe mode '{}' (allowed: {})", v, unsafety::ALLOWED)),
                }
            }
            _ if a.starts_with("--edition=") => {
                edition::flag_set(&a["--edition=".len()..])?;
            }
            _ if a.starts_with("--moves=") => {
                let v = &a["--moves=".len()..];
                match moveonly::parse(v) {
                    Some(on) => moveonly::set_enabled(on),
                    None => return Err(format!("unknown moves mode '{}' (allowed: {})", v, moveonly::ALLOWED)),
                }
            }
            _ if a.starts_with("--borrow=") => {
                let v = &a["--borrow=".len()..];
                match borrowmode::parse(v) {
                    Some(level) => borrowmode::set_level(level),
                    None => return Err(format!("unknown borrow mode '{}' (allowed: {})", v, borrowmode::ALLOWED)),
                }
            }
            _ if a.starts_with("--race=") => {
                let v = &a["--race=".len()..];
                match race::parse(v) {
                    Some(mode) => race::set_mode(mode),
                    None => return Err(format!("unknown race mode '{}' (allowed: {})", v, race::ALLOWED)),
                }
            }
            _ if a.starts_with("--send-check=") => {
                let v = &a["--send-check=".len()..];
                match sendcheck::parse(v) {
                    Some(on) => sendcheck::set_enabled(on),
                    None => return Err(format!("unknown send-check mode '{}' (allowed: {})", v, sendcheck::ALLOWED)),
                }
            }
            _ if a.starts_with("--ownership=") => {
                let v = &a["--ownership=".len()..];
                match own::parse(v) {
                    Some(m) if gcfree::enabled() && m != own::Mode::Strict => {
                        return Err(gcfree::ownership_error());
                    }
                    Some(m) => own::set_mode(m),
                    None => return Err(format!("unknown ownership mode '{}' (allowed: {})", v, own::ALLOWED)),
                }
            }
            _ if a.starts_with("--opt-level=") => {
                let v = &a["--opt-level=".len()..];
                match opt::Level::from_str(v) {
                    Some(l) => {
                        optcfg.level = l;
                        optimize = l != opt::Level::Dev;
                    }
                    None => {
                        return Err(format!(
                            "unknown build level '{}' (allowed: dev, dev-fast, release-safe, release-fast)",
                            v
                        ))
                    }
                }
            }
            _ if a.starts_with("--no-pass=") => {
                let v = &a["--no-pass=".len()..];
                if !opt::OptConfig::is_known(v) {
                    return Err(format!(
                        "unknown optimization pass '{}' — '--list-passes' shows all",
                        v
                    ));
                }
                optcfg.disabled.push(v.to_string());
            }
            _ if a.starts_with("--strlit=") => {
                // Module str: make the literal path (Bytes/Str/Str16, escapes, WTF-16)
                // checkable without a source file.
                match strings::strlit_report(&a["--strlit=".len()..]) {
                    Ok(rep) => {
                        print!("{}", rep);
                        std::process::exit(0);
                    }
                    Err(e) => {
                        driver_error!("{}", e);
                        std::process::exit(1);
                    }
                }
            }
            "-c" | "--object" => only_object = true,
            "--shared" => {
                shared = true;
                only_object = true;
                target::pic_set(true);
                target::shared_set(true);
            }
            _ if a.starts_with("--header=") => header = Some(a["--header=".len()..].to_string()),
            _ if a.starts_with("--def=") => def_file = Some(a["--def=".len()..].to_string()),
            _ if a.starts_with("--profile=") => {
                if let Err(e) = prof::flag_set(&a["--profile=".len()..]) {
                    return Err(e);
                }
            }
            // ROUND 80: the second machine. Without this option nothing
            // changes -- `target::active()` answers `x86_64-linux` and every
            // path below is the one that has always been walked.
            // ROUND MOBIL (Certus): position independent code for a
            // shared library. Without the flag every output stays
            // character for character what it was.
            "--pic" => target::pic_set(true),
            _ if a.starts_with("--target=") => {
                if let Err(e) = target::flag_set(&a["--target=".len()..]) {
                    return Err(e);
                }
            }
            // ROUND WINDOWS: a WINDOW program is not a console program;
            // without this a black console opens next to it.
            _ if a.starts_with("--win-subsystem=") => {
                if let Err(e) = win::set_subsystem(&a["--win-subsystem=".len()..]) {
                    return Err(e);
                }
            }
            // ROUND TEMPO 2: the CPU level. `avx` allows the
            // three-operand form (VEX) -- it saves, in every
            // floating-point calculation, the copy that SSE forces.
            _ if a.starts_with("--cpu=") => {
                if let Err(e) = target::cpu_set(&a["--cpu=".len()..]) {
                    return Err(e);
                }
            }
            "--keep-asm" => keep_asm = true,
            "--asm-intern" => asm_intern::set(true),
            "--asm-as" => asm_intern::set(false),
            "--stats" => stats = true,
            "--timings" => timings = true,
            _ if a.starts_with("--deps-out=") => {
                deps_out = Some(a["--deps-out=".len()..].to_string());
            }
            "--test" => test_mode = true,
            "--no-run" => no_run = true,
            "--no-cache" => no_cache = true,
            _ if a.starts_with("--format=") => {
                let v = &a["--format=".len()..];
                match testrun::Format::from_str(v) {
                    Some(fm) => test_format = fm,
                    None => return Err(format!("unknown format '{}' (json, tap)", v)),
                }
            }
            _ if a.starts_with("--test-limit=") => {
                let v = &a["--test-limit=".len()..];
                match v.parse::<u32>() {
                    Ok(n) => test_limit = n,
                    Err(_) => return Err(format!("'--test-limit={}' is no number", v)),
                }
            }
            // ROUND FIRN-ENV: the allow list of the build time environment
            // (env.rs). Deliberately an option of the BUILD and not of the
            // program: the environment belongs to whoever translates, so
            // the permission does too.
            "--wasm-threads" => wasm_threads = wasm_threads::ThreadsMode::On,
            _ if a.starts_with("--wasm-threads=") => {
                wasm_threads = wasm_threads::parse_threads_mode(&a["--wasm-threads=".len()..])?;
            }
            _ if a.starts_with("--wasm-max-memory=") => {
                wasm_max_memory_pages = wasm_threads::parse_max_memory_mib(&a["--wasm-max-memory=".len()..])?;
            }
            "--env-log" => env_log = true,
            _ if a.starts_with("--env-allow=") => {
                let v = &a["--env-allow=".len()..];
                if v.is_empty() {
                    return Err("--env-allow expects a prefix, e.g. --env-allow=FV_".to_string());
                }
                env_allow.push(v.to_string());
            }
            "-o" => {
                i += 1;
                match args.get(i) {
                    Some(p) => output = Some(PathBuf::from(p)),
                    None => return Err("-o expects a path".to_string()),
                }
            }
            // Round 48: the build driver. Both options take their
            // directory as a SEPARATE argument — `firnc1` reads the
            // command line the same way.
            "--package" => {
                i += 1;
                match args.get(i) {
                    Some(p) => package = Some(p.clone()),
                    None => return Err("--package expects a directory".to_string()),
                }
            }
            // ROUND 93: the two lock options take no value — they belong to
            // the `--package` build and are read the same way in `firnc1`.
            "--lock" => lock_write = true,
            "--locked" => lock_check = true,
            "--package-info" => {
                i += 1;
                match args.get(i) {
                    Some(p) => package_info = Some(p.clone()),
                    None => return Err("--package-info expects a directory".to_string()),
                }
            }
            _ => {
                if let Some(rest) = a.strip_prefix("--emit=") {
                    emit = match rest {
                        "exe" => Emit::Exe,
                        "asm" => Emit::Asm,
                        "fir" => Emit::FirOpt,
                        "fir-raw" => Emit::FirRaw,
                        "fir-opt" => Emit::FirOpt,
                        "comptime" => Emit::Comptime,
                        "tokens" => Emit::Tokens,
                        "ast-canon" => Emit::AstCanon,
                        "layout" => Emit::LayoutCanon,
                        "types" => Emit::TypesCanon,
                        "ast" => Emit::Ast,
                        other => return Err(format!("unknown output target '{}'", other)),
                    };
                } else if let Some(p) = a.strip_prefix("-o") {
                    if !p.is_empty() {
                        output = Some(PathBuf::from(p));
                    }
                } else if a.starts_with('-') {
                    return Err(format!("unknown option '{}'", a));
                } else if input.is_none() {
                    input = Some(PathBuf::from(a));
                } else {
                    return Err("more than one input file given".to_string());
                }
            }
        }
        i += 1;
    }
    if input.is_none() && package.is_none() && package_info.is_none() {
        return Err(format!("no input file given (.{})", config::FILE_EXT));
    }
    Ok(Options {
        env_allow,
        env_log,
        wasm_threads,
        wasm_max_memory_pages,
        input,
        output,
        lock: lock_write,
        locked: lock_check,
        package,
        package_info,
        emit,
        optimize,
        keep_asm,
        stats,
        optcfg,
        only_object,
        shared,
        header,
        def_file,
        timings,
        deps_out,
        test_mode,
        test_format,
        test_limit,
        no_run,
        no_cache,
    })
}

fn main() {
    heaptrim::setup();
    brand_compat::apply_env_aliases();
    #[cfg(windows)]
    let _ = target::flag_set("x86_64-windows");
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print!("{}", usage());
        std::process::exit(2);
    }
    // ROUND 64: the language server. It has no input file and no output
    // file -- it speaks the Language Server Protocol over standard
    // input/output and lives as long as the editor does.
    // `vscode-languageclient` (and other clients) append `--stdio`, the only transport here.
    if args[0] == "--lsp" && args[1..].iter().all(|a| a == "--stdio") {
        std::process::exit(lsp::serve());
    }
    if args[0] == "check" {
        std::process::exit(check::cli::run(&args[1..]));
    }
    // ROUND KODIERER: `--object-only` takes a finished .s file and makes an
    // object file out of it -- the way `tools/kodierer/compare.py` sends the
    // same text once through `as` and once through the own encoder. Without
    // the language front end, so that the comparison really measures only the
    // encoder.
    if args.iter().any(|a| a == "--object-only") {
        std::process::exit(object_only(&args));
    }
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(e) => {
            driver_error!("{}", e);
            eprintln!("note: '{} --help' shows the options", config::compiler_name());
            std::process::exit(2);
        }
    };
    std::process::exit(run_and_report(&opts));
}

fn run_and_report(opts: &Options) -> i32 {
    let rc = run(opts);
    // ROUND FIRN-ENV: the manifest stands HERE and not inside `run`, so that
    // it is printed on every path -- also when the translation stops with an
    // error. Which variables were read is exactly the question one asks when
    // two builds came out different.
    if opts.env_log {
        eprint!("{}", env::manifest());
    }
    rc
}

/// `--object-only [--asm-intern] [--target=…] -o <out.o> <in.s>`
fn object_only(args: &[String]) -> i32 {
    let mut out: Option<PathBuf> = None;
    let mut inp: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--object-only" => {}
            "--asm-intern" => asm_intern::set(true),
            "--asm-as" => asm_intern::set(false),
            "-o" => {
                i += 1;
                out = args.get(i).map(PathBuf::from);
            }
            a if a.starts_with("--target=") => {
                if let Err(e) = target::flag_set(&a["--target=".len()..]) {
                    driver_error!("{}", e);
                    return 2;
                }
            }
            a if a.starts_with('-') => {}
            a => inp = Some(PathBuf::from(a)),
        }
        i += 1;
    }
    let (inp, out) = match (inp, out) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            driver_error!("--object-only needs <in.s> and -o <out.o>");
            return 2;
        }
    };
    match assemble(&inp, &out) {
        Ok(()) => 0,
        Err(c) => c,
    }
}

fn run(opts: &Options) -> i32 {
    // Round 49: the marker "runtime included" belongs to the start of a
    // compilation (codegen_x86::emit prints the state block afterwards).
    crate::gc::runtime_reset();
    // ROUND 89: the table of global variables belongs to ONE compilation
    // (statics.rs), like the panic message table of round 72.
    crate::statics::reset();
    // ROUND 72 (SPEC section 13, item L9): does THIS build level check
    // integer arithmetic? Set once, read by `lower.rs` for every "+ - * /"
    // and narrowing "as".
    crate::checkmode::set_from_level(opts.optcfg.level);
    // ROUND FIRN-ENV (env.rs): WHICH environment variables this translation
    // may read, and whether it says so. Set once, before the first file is
    // parsed -- the parser is where `__env_or` is resolved.
    crate::env::configure(&opts.env_allow, opts.env_log);
    // The sentence stands here and not in `parse_args`, because `firnc1`
    // has to write it CHARACTER FOR CHARACTER and has no `--help` remark
    // there (round 48).
    if opts.package.is_some() && opts.input.is_some() {
        driver_error!("--package and an input file are mutually exclusive");
        return 2;
    }
    // ROUND 93: `--lock`/`--locked` are options OF THE BUILD DRIVER. Without
    // `--package` there is no manifest that a lock file could belong to, and
    // silently doing nothing would be the worst of the three possible
    // answers.
    if opts.package.is_none() && (opts.lock || opts.locked) {
        let which = if opts.locked { "--locked" } else { "--lock" };
        eprint!("{}", codes::coded_report(&lock::text_needs_package(which)));
        return 2;
    }
    // --- `--package-info`: read the manifest, check it, report (round 48) ---
    if let Some(dir) = &opts.package_info {
        match package_world::World::ab_root(dir) {
            Ok(w) => {
                print!("{}", package::info_text(&w.packages[0].manifest, dir));
                return 0;
            }
            Err(t) => {
                eprint!("{}", codes::coded_report(&t));
                return 2;
            }
        }
    }
    // --- Package world: with `--package` the project named, otherwise the
    // manifest above the source file (without one the world is empty and
    // nothing changes compared to round 47).
    let (world, input, target_out_manifest) = match &opts.package {
        Some(dir) => {
            let w = match package_world::World::ab_root(dir) {
                Ok(w) => w,
                Err(t) => {
                    eprint!("{}", codes::coded_report(&t));
                    return 2;
                }
            };
            let m = &w.packages[0].manifest;
            if m.start.is_empty() {
                driver_error!(
                    "{}: the manifest has no entry point ('start <path>')",
                    w.packages[0].manifestpfad
                );
                return 2;
            }
            let start = PathBuf::from(package::join(dir, &m.start));
            let target = PathBuf::from(package::join(dir, &m.name));
            (w, start, Some(target))
        }
        None => {
            let p = match &opts.input {
                Some(p) => p.clone(),
                None => {
                    driver_error!("no input file given (.{})", config::FILE_EXT);
                    return 2;
                }
            };
            let w = match package_world::World::ab_file(&p.display().to_string()) {
                Ok(w) => w,
                Err(t) => {
                    eprint!("{}", codes::coded_report(&t));
                    return 2;
                }
            };
            (w, p, None)
        }
    };
    if let Some(root) = world.packages.first() {
        edition::manifest_set(&root.manifest.edition);
    }
    let path = &input;
    if let Err(e) = pgo::finish_config(opts.output.as_deref(), path).and_then(|_| pgo::check_target()) {
        driver_error!("{}", e);
        return 2;
    }
    let cache_dir = cache_dir_for(opts);
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let manifest_paths: Vec<String> = world.packages.iter().map(|p| p.manifestpfad.clone()).collect();
    let resolve_key = match &cache_dir {
        Some(_) if !opts.lock && !opts.locked => buildcache::resolve_key(&cli_args, &manifest_paths),
        _ => None,
    };
    if let (Some(dir), Some(rkey)) = (&cache_dir, &resolve_key) {
        if let Some(key) = cachemanifest::lookup(dir, rkey) {
            if let Some(code) = cache_hit(opts, path, &target_out_manifest, dir, &key) {
                return code;
            }
        }
    }
    // --- Resolve modules (root file + all 'import' modules) ---
    let files = match modules::resolve(path, &world) {
        Ok(f) => f,
        Err(modules::Error::Package(t)) => {
            eprint!("{}", codes::coded_report(&t));
            return 2;
        }
        Err(modules::Error::Diag(d)) => {
            // Print errors of the module resolution using the usual format.
            let src = std::fs::read_to_string(path).unwrap_or_default();
            let mut dg = diag::Diags::new(&path.display().to_string(), &src);
            dg.report(d);
            return report(&dg);
        }
    };
    if let Some(out) = &opts.deps_out {
        let mut text = String::new();
        for f in &files {
            let abs = std::fs::canonicalize(&f.path).unwrap_or_else(|_| f.path.clone());
            text.push_str(&abs.display().to_string());
            text.push('\n');
        }
        if std::fs::write(out, text.as_bytes()).is_err() {
            driver_error!("cannot write '{}'", out);
            return 2;
        }
    }
    // --- ROUND 93: the lock file. It sits HERE, between resolving and
    // compiling: the input of the build is complete (every module is found
    // and read), and not one instruction has been emitted yet. So
    // `--locked` refuses BEFORE the work, the way `cargo build --locked`
    // does, and never silently builds something else than the file says.
    if opts.lock || opts.locked {
        let dir = opts.package.clone().unwrap_or_default();
        let lockpath = package::join(&dir, lock::LOCKFILE);
        let cwd = package_world::cwd();
        let computed = match lock::text(&world, &files, &cwd) {
            Ok(t) => t,
            Err(e) => {
                eprint!("{}", codes::coded_report(&e));
                return 2;
            }
        };
        if opts.locked {
            let lockpath = package::join(&dir, &crate::brand_compat::existing_name(&dir, lock::LOCKFILE, brand::LEGACY_LOCK_FILE));
            match std::fs::read_to_string(&lockpath) {
                Ok(found) => {
                    if let Some(note) = lock::difference(&found, &computed) {
                        eprint!("{}", codes::coded_report(&lock::text_mismatch(&lockpath, &note)));
                        return 2;
                    }
                }
                Err(_) => {
                    eprint!("{}", codes::coded_report(&lock::text_missing(&lockpath)));
                    return 2;
                }
            }
        } else if std::fs::write(&lockpath, computed.as_bytes()).is_err() {
            // Without the reason of the operating system: `firnc1` has no
            // `strerror`, and the two compilers have to say the same sentence.
            driver_error!("cannot write '{}'", lockpath);
            return 2;
        }
    }
    let root = match files.first() {
        Some(f) => f,
        None => {
            driver_error!("no source file");
            return 2;
        }
    };
    if cache_dir.is_none() {
        buildcache::log("off");
    }
    let cache_key = match &cache_dir {
        Some(_) => buildcache::key(&cli_args, &files, &manifest_paths),
        None => None,
    };
    if let (Some(dir), Some(key)) = (&cache_dir, &cache_key) {
        if let Some(code) = cache_hit(opts, path, &target_out_manifest, dir, key) {
            if let Some(rkey) = &resolve_key {
                cachemanifest::store(dir, rkey, key);
            }
            return code;
        }
        buildcache::log("miss");
    }
    let mut dg = diag::Diags::new(&root.path.display().to_string(), &root.src);
    for f in files.iter().skip(1) {
        dg.add_file(&f.path.display().to_string(), &f.src);
    }
    // Line table for .debug_line: instruction-exact only without the optimizer.
    // The file names come out of `modules::resolve` and are, since round 93,
    // already relative to the working directory
    // (`package_world::build_path`) — the artifact must not name the
    // machine it was built on.
    dwarf::reset(
        files.iter().map(|f| f.path.display().to_string()).collect(),
        !opts.optimize,
    );

    if opts.emit == Emit::TypesCanon {
        let toks = lexer::lex(&root.src, &mut dg);
        let prog = parser::parse(&toks, &mut dg);
        if dg.has_errors() {
            dg.print();
            return 1;
        }
        match sema::check(&prog, &mut dg) {
            Some(info) => {
                print!("{}", ast_canon::render_typed(&prog, &info));
                0
            }
            None => {
                dg.print();
                1
            }
        };
        return if dg.has_errors() { 1 } else { 0 };
    }

    if opts.emit == Emit::LayoutCanon {
        let toks = lexer::lex(&root.src, &mut dg);
        let prog = parser::parse(&toks, &mut dg);
        if dg.has_errors() {
            dg.print();
            return 1;
        }
        print!("{}", layout_canon::render(&prog));
        return 0;
    }

    if opts.emit == Emit::AstCanon {
        // The root file ONLY, BEFORE merging the modules and before
        // monomorphization: the parser written in Firn sees exactly one
        // file too. Anything else would be no comparison but a comparison with
        // something else.
        let toks = lexer::lex(&root.src, &mut dg);
        let prog = parser::parse(&toks, &mut dg);
        if dg.has_errors() {
            dg.print();
            return 1;
        }
        print!("{}", ast_canon::render(&prog));
        return 0;
    }

    if opts.emit == Emit::Tokens {
        let toks = lexer::lex(&root.src, &mut dg);
        for t in &toks {
            // ROUND 71: a float token carries two bit patterns since this
            // round. The dump shows the binary64 alone, exactly as before --
            // the token stream is a fixed interface (tools/lex_compare.sh),
            // and the second pattern is derivable from the first one anyway
            // for everybody who wants it.
            match &t.kind {
                lexer::TokKind::Float(bits, _) => {
                    println!("{:>4}:{:<4} Float({})", t.span.line, t.span.col, bits)
                }
                k => println!("{:>4}:{:<4} {:?}", t.span.line, t.span.col, k),
            }
        }
        dg.print();
        return if dg.has_errors() { 1 } else { 0 };
    }

    // ROUND 82: from here on the phases are measured (`--timings`).
    let mut tm = Timings::new(opts.timings);
    // --- Lexer + parser per module, merged afterwards ---
    race::set_user_files(userfiles::ids(&files, &world));
    unsafety::set_user_files(userfiles::ids(&files, &world));
    let mut prog = match modules::build_program(&files, &mut dg) {
        Some(p) => p,
        None => return report(&dg),
    };
    // --- comptime: compile the produced source text in the SAME run (SPEC §6.4)
    //
    // The `comptime { … }` blocks run BEFORE the type check. What they write
    // through `emit_*` is lexed here, parsed and appended to the program —
    // after that the type checker sees no difference to hand written source
    // text. Exactly that is what acceptance point 6 demands for the Unicode,
    // Web IDL and CSS tables of a browser.
    tm.mark("lex+parse");
    let base = root
        .path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let generated = comptime::run_blocks_out(&prog, &mut dg, &base);
    if !generated.is_empty() && !dg.has_errors() {
        let file = dg.add_file("<comptime>", &generated);
        // The line table has to know that same file too, otherwise the code
        // generator produces `.loc` directives with a number that `as` does
        // not know ("unassigned file number").
        dwarf::add_file("<comptime>");
        let toks = lexer::lex_file(&generated, file, &mut dg);
        // `parse_module`, not `parse`: `parse` resets every registry of this
        // compilation (generic templates and instantiations, gc classes,
        // `str`, error sets) -- the injected text would wipe out what the
        // program's own files registered (round MODGEN).
        let mut extra = parser::parse_module(&toks, &mut dg, file, 0);
        // The expression ids of the addition start at 0 and have to move behind
        // those of the main program.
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
        if opts.emit == Emit::Comptime {
            print!("{}", generated);
            return if dg.has_errors() { report(&dg) } else { 0 };
        }
    }

    // --- ROUND 94: `--test` -- the runner becomes the entry point --------
    //
    // The same shape as the `comptime` injection above, and for the same
    // reason: source text that arises DURING the compilation is lexed,
    // parsed and appended, after which the type checker sees no difference
    // to hand written text. What is generated here is the runtime half
    // (`lib/test/runner.fi`, embedded) plus one `main` that names every
    // `#[test]` function with its position.
    if opts.test_mode && !dg.has_errors() {
        let found = testrun::tests_of(&prog);
        if found.is_empty() {
            driver_error!(
                "no '#[test]' function in '{}' -- nothing to run",
                path.display()
            );
            return 2;
        }
        // Only cases with the right signature; a wrong one is reported by
        // the type checker below, and generating a call to it would produce a
        // SECOND error about generated text the programmer never wrote.
        let cases: Vec<&crate::ast::FnDecl> = found
            .into_iter()
            .filter(|f| f.params.is_empty() && f.ret.is_none() && f.extern_info.is_none())
            .collect();
        if let Some(m) = prog.funcs.iter().find(|f| f.name == "main") {
            // The runner IS the entry point. Two of them would be a linker
            // error a hundred lines further down, with no mention of --test.
            dg.error(
                m.span,
                "with '--test' the entry point is the test runner -- this file must not declare 'main' itself",
            );
            return report(&dg);
        }
        let names: Vec<String> = cases
            .iter()
            .map(|c| dg.file_name(c.span.file).to_string())
            .collect();
        let src = testrun::harness(&cases, &names, opts.test_format, opts.test_limit);
        let count = cases.len();
        let file = dg.add_file("<test runner>", &src);
        dwarf::add_file("<test runner>");
        let toks = lexer::lex_file(&src, file, &mut dg);
        // `parse_module`, not `parse` -- see the comptime injection above:
        // a reset here made every generic (`Vec[T]`) and every `str` method
        // of the tested files unknown under `--test` (round MODGEN).
        let mut extra = parser::parse_module(&toks, &mut dg, file, 0);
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
        if opts.stats {
            eprintln!("test: {} cases", count);
        }
    }

    // --- ROUND WINDOWS (r33): the system seam --------------------------
    //
    // The same shape as the `comptime` injection above and the `--test`
    // one: source text that arises DURING the compilation is lexed, parsed
    // and appended. What is injected is `win_seam.rs` -- the layer that
    // answers a `syscall(...)` over Win32, written in Firn. It goes in
    // whenever the target is Windows, because `_start` itself calls into
    // it (standard handles, command line) even in a program that never
    // says `syscall`.
    if target::windows() && !dg.has_errors() {
        let src = win_seam::source();
        let file = dg.add_file("<windows seam>", &src);
        dwarf::add_file("<windows seam>");
        let toks = lexer::lex_file(&src, file, &mut dg);
        let mut extra = parser::parse_module(&toks, &mut dg, file, 0);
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
        win::note_baseline();
    }

    tm.mark("comptime");
    // --- #[arch(...)]: keep the definitions of the active machine only.
    // Before anything looks at a type or a register name (archsel.rs).
    archsel::select(&mut prog, &mut dg);
    if dg.has_errors() {
        return report(&dg);
    }
    // --- Monomorphization of generic templates (module types) ---
    mono::expand(&mut prog, &mut dg);
    // r664: default + named arguments -> plain positional calls (dargs/)
    let mut dargs_pending = dargs::apply(&mut prog, &mut dg);
    while !dargs_pending.is_empty() && !dg.has_errors() {
        // r705: some method calls need the receiver type for their defaults:
        // a first type check (diagnostics thrown away) records which method
        // each call reaches, then the calls are finished (dargs/). A call
        // inside the arguments of another one shows up in a later round.
        let mut scratch = diag::Diags::new(&root.path.display().to_string(), &root.src);
        impls::log_begin();
        let _ = sema::check(&prog, &mut scratch);
        let resolved: crate::fx::HashMap<ast::ExprId, String> = impls::log_take().into_iter().collect();
        let rest = dargs::apply_late(&mut prog, &mut dg, &dargs_pending, &resolved, false);
        if rest.len() >= dargs_pending.len() {
            dargs::apply_late(&mut prog, &mut dg, &rest, &resolved, true);
            break;
        }
        dargs_pending = rest;
    }
    // r715: lambda sugar `|x| e` -> `fn(x: T) -> R { return e }` (lambda.rs)
    if !dg.has_errors() {
        lambda::apply(&mut prog, &mut dg);
        dargs::finish(&mut prog);
        closure_escape::analyse(&prog);
        // r742b: generic calls and literals without type arguments that nothing inferred
        if !dg.has_errors() {
            mono::check_bare_values(&prog, &mut dg);
        }
    }
    if !dg.has_errors() {
        contracts::prepare(&mut prog, &mut dg);
    }
    tm.mark("mono");
    if opts.emit == Emit::Ast && !dg.has_errors() {
        println!("{:#?}", prog);
        println!("\n// statement overview (line:column kind)");
        for f in &prog.funcs {
            println!("fn {}:", f.name);
            for s in &f.body.stmts {
                let sp = s.span();
                println!("  {}:{} {}", sp.line, sp.col, s.kind_name());
            }
        }
        return 0;
    }
    if dg.has_errors() {
        return report(&dg);
    }

    // --- Type checker ---
    optresolve::apply(&mut prog, &mut dg);
    if dg.has_errors() {
        return report(&dg);
    }
    let info = match lazy_methods::check(&mut prog, &mut dg) {
        Some(i) => i,
        None => {
            if !dg.has_errors() {
                driver_error!("internal error in the type checker without message");
                return 1;
            }
            return report(&dg);
        }
    };
    tm.mark("sema");
    if dg.has_errors() {
        return report(&dg);
    }

    contracts::prove(&mut prog, &info, &mut dg);
    tm.mark("contracts");
    if dg.has_errors() {
        return report(&dg);
    }

    // --- Lowering to FIR ---
    let pruning = prune::applicable(opts.only_object, matches!(opts.emit, Emit::Exe | Emit::Asm | Emit::Check));
    let lowered = if pruning {
        lower::lower_reach(&prog, &info, &mut dg)
    } else {
        lower::lower(&prog, &info, &mut dg)
    };
    let mut module = match lowered {
        Some(m) => m,
        None => {
            if !dg.has_errors() {
                driver_error!("internal error during lowering without message");
                return 1;
            }
            return report(&dg);
        }
    };
    if dg.has_errors() {
        return report(&dg);
    }
    asyncfn::split::run(&mut module);

    let has_comptime = !prog.comptime_blocks.is_empty();
    if opts.emit == Emit::Check {
        // The process ends right after a check, so freeing the program only
        // costs time.
        std::mem::forget((info, prog, module));
        tm.mark("lower");
        tm.print();
        if let (Some(dir), Some(key)) = (&cache_dir, &cache_key) {
            if !buildcache::tainted() && !has_comptime && check::verdict::store(dir, key) {
                if let Some(rkey) = &resolve_key {
                    cachemanifest::store(dir, rkey, key);
                }
            }
        }
        return 0;
    }
    drop(info);
    drop(prog);
    heaptrim::release_free_pages();
    tm.mark("lower");
    if opts.stats {
        eprintln!(
            "target:     {}\nprofile:    {}{}",
            target::active().name(),
            prof::name(),
            if core::block_count() > 0 {
                format!("  ({} asm blocks)", core::block_count())
            } else {
                String::new()
            }
        );
        eprintln!(
            "fir (raw):  {} functions, {} blocks, {} instructions",
            module.funcs.len(),
            module.block_count(),
            module.inst_count()
        );
    }

    if opts.emit == Emit::FirRaw {
        print!("{}", module.to_text());
        return 0;
    }

    pgo::hash::record(&module);
    fncache_open(opts, &cli_args, &manifest_paths);

    // --- Optimizer ---
    if opts.optimize {
        let optcfg = opts.optcfg.clone();
        let st = opt::optimize_with(&mut module, &optcfg);
        if std::env::var(format!("{}_OPT_STATS", config::compiler_name().to_uppercase())).is_ok() {
            eprintln!(
                "opt: {} constants folded, {} instructions removed, {} blocks removed",
                st.folded, st.removed_insts, st.removed_blocks
            );
        }
    }

    // ROUND 92 -- there is deliberately NO phi check here.
    //
    // Between two passes the entry lists are allowed to be out of date: a
    // `brcond` that `simplify-term` turns into a `br` removes an edge and
    // leaves an entry behind, and the next `mem2reg` round trims it. Making
    // that an error here would report normal work as a fault.
    //
    // The check that BINDS sits in `phi.rs`, after `simplify_phis` and
    // before a single instruction is emitted, and it runs in every build,
    // not behind an environment variable. `FIRN_VERIFY_PHI=2` is the
    // debugging aid on top of it (`opt.rs::phi_check`): it names the pass
    // that broke something, and a "TWO entries for bb..." line from it is
    // always a bug, while a count mismatch may be one of the transients
    // described above.

    tm.mark("optimizer");
    if opts.stats {
        eprintln!(
            "fir (opt):  {} functions, {} blocks, {} instructions",
            module.funcs.len(),
            module.block_count(),
            module.inst_count()
        );
    }

    if opts.emit == Emit::FirOpt {
        print!("{}", module.to_text());
        return 0;
    }

    if pruning {
        let dropped = prune::before_codegen(&mut module);
        if opts.stats {
            eprintln!("prune:      {} functions dropped after the optimizer", dropped);
        }
    }
    heaptrim::release_free_pages();
    tm.mark("prune");

    // --- Codegen ---
    //
    // ROUND 80: the ONE place at which the machine is chosen. Everything
    // above this line -- lexer, parser, checker, lowering, optimizer -- has
    // no idea which machine it is working for, and that is the whole point
    // of the round.
    // ROUND 92 -- PHI ELIMINATION, and it happens exactly once, here.
    //
    // `mem2reg.rs` builds phi nodes; no machine has one. Every backend could
    // take them apart for itself, and there are three of them -- that is the
    // shape round 90's bug had (one question, three answers, two of them
    // silently out of date). So the phis become copies ONCE, on FIR, and
    // every code generator below this line reads the same phi-free
    // instruction list it read before round 92.
    if let Err(e) = phi::eliminate(&mut module) {
        driver_error!("{}", e);
        return 1;
    }
    // ROUND TK2 (r136): the same for the recursive callers kept for the frame
    // budget (codegen_x86::emit chooses between the two bodies).
    {
        let mut kept = inline::rec_originals_take();
        if let Err(e) = phi::eliminate_all(kept.values_mut()) {
            driver_error!("{}", e);
            return 1;
        }
        inline::rec_originals_put(kept);
        let mut small = inline::rec_small_take();
        if let Err(e) = phi::eliminate_all(small.values_mut()) {
            driver_error!("{}", e);
            return 1;
        }
        inline::rec_small_put(small);
    }
    // ROUND WASM: the third target writes no assembler text. Its module is
    // finished in memory, so it leaves the pipeline here, before `as`/`ld`.
    if target::active().is_wasm() {
        let store = match (&cache_dir, &cache_key) {
            (Some(dir), Some(key)) if !buildcache::tainted() && !has_comptime => Some((dir.clone(), key.clone())),
            (Some(_), Some(_)) => {
                buildcache::log("skip");
                None
            }
            _ => None,
        };
        let manifest = match (&store, &resolve_key) {
            (Some((dir, key)), Some(rkey)) => Some((dir.clone(), rkey.clone(), key.clone())),
            _ => None,
        };
        fncache::close();
        return emit_wasm(opts, &module, path, target_out_manifest, &mut tm, store, manifest);
    }
    pgo::instrument::plan(&module);
    let emitted = match target::arch() {
        target::Arch::X86_64 => codegen_x86::emit(&module),
        target::Arch::Aarch64 => codegen_a64::emit(&module),
        target::Arch::Wasm32 => unreachable!("handled above"),
    };
    let asm = match emitted {
        Ok(a) => a,
        Err(e) => {
            driver_error!("{}", e);
            return 1;
        }
    };

    // The assembler works on the text alone and is the last memory peak.
    drop(module);
    heaptrim::release_free_pages();
    tm.mark("codegen");
    let mut slot = None;
    if let (Some(dir), Some(key)) = (&cache_dir, &cache_key) {
        if !buildcache::tainted() && !has_comptime {
            let link = buildcache::LinkInfo::capture();
            let extras = cacheextras::Extras::of_this_build();
            if let Some(object_key) = buildcache::store(dir, key, &link, &extras, cached_text(opts, &asm)) {
                buildcache::log("store");
                slot = Some(buildcache::Slot { dir: dir.clone(), key: key.clone(), objects: object_key });
                if let Some(rkey) = &resolve_key {
                    cachemanifest::store(dir, rkey, key);
                }
            }
        } else {
            buildcache::log("skip");
        }
    }
    let link = buildcache::LinkInfo::capture();
    let status = finish(opts, path, target_out_manifest, Some(&asm), None, &link, slot.as_ref(), &mut tm);
    // The assembler is the last user of the function cache.
    fncache::close();
    status
}

fn cache_hit(opts: &Options, path: &Path, target_out_manifest: &Option<PathBuf>, dir: &PathBuf, key: &str) -> Option<i32> {
    if opts.emit == Emit::Check {
        return check::verdict::replay(dir, key).then(|| {
            buildcache::log("hit");
            0
        });
    }
    if target::active().is_wasm() {
        let binary = buildcache::lookup_wasm(dir, key)?;
        let out = wasm_output(opts, path, target_out_manifest.clone());
        std::fs::write(&out, &binary).ok()?;
        buildcache::log("hit");
        return Some(0);
    }
    let head = buildcache::lookup_head(dir, key)?;
    let slot = buildcache::Slot { dir: dir.clone(), key: key.to_string(), objects: head.object_key.clone() };
    let object = if opts.emit == Emit::Exe && !opts.keep_asm {
        objcache::load(&slot)
    } else {
        None
    };
    let asm = if object.is_some() { None } else { head.read_asm().filter(|t| !t.is_empty()) };
    if object.is_none() && asm.is_none() {
        return None;
    }
    buildcache::log("hit");
    head.extras.replay();
    if object.is_some() {
        buildcache::log("objload");
    }
    let mut tm = Timings::new(false);
    Some(finish(opts, path, target_out_manifest.clone(), asm.as_deref(), object, &head.link, Some(&slot), &mut tm))
}

fn cache_dir_for(opts: &Options) -> Option<PathBuf> {
    let cacheable = matches!(opts.emit, Emit::Exe | Emit::Asm | Emit::Check)
        && !opts.no_cache
        && !buildcache::disabled_by_env()
        && !contracts::keep_checks()
        && !opts.stats
        && !pgo::active()
        && !opts.timings
        && !opts.env_log
        && opts.header.is_none()
        && opts.def_file.is_none()
        && opts.deps_out.is_none()
        && (!target::active().is_wasm() || (opts.emit == Emit::Exe && !opts.test_mode && !opts.only_object));
    if !cacheable {
        return None;
    }
    buildcache::cache_dir()
}

/// The function cache also serves builds the whole build cache skips (hidden
/// inputs, `--timings`): its keys hold the functions themselves.
fn fncache_open(opts: &Options, cli_args: &[String], manifest_paths: &[String]) {
    if opts.no_cache || buildcache::disabled_by_env() || !opts.optimize {
        return;
    }
    let (Some(dir), Some(identity)) = (buildcache::cache_dir(), buildcache::function_key(cli_args, manifest_paths)) else {
        return;
    };
    fncache::open(&dir, identity, &opts.optcfg);
}

/// With the integrated assembler the object travels with the entry and is all
/// a hit needs; the assembler text (tens of megabytes) is only kept for builds
/// that read it back: `--emit=asm` and the system `as`, whose version may change.
fn cached_text<'a>(opts: &Options, asm: &'a str) -> &'a str {
    let object_is_enough = opts.emit == Emit::Exe && !opts.keep_asm && asm_intern::get() && !target::macos();
    if object_is_enough { "" } else { asm }
}

fn output_path(opts: &Options, path: &Path, target_out_manifest: Option<PathBuf>) -> PathBuf {
    opts.output
        .clone()
        .or(target_out_manifest)
        .unwrap_or_else(|| {
            // ROUND 94: a test binary is not the program, so it does not take
            // the program's name -- `x.fi` becomes `x.test`.
            let d = default_output(path);
            if opts.test_mode {
                d.with_extension("test")
            } else {
                d
            }
        })
}

fn scratch_path(out: &Path, ext: &str) -> PathBuf {
    let stem = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    out.with_file_name(format!(".{}.{}.{}", stem, std::process::id(), ext))
}

fn make_object(
    asm: Option<&str>,
    cached: &mut Option<Vec<u8>>,
    asm_path: &Path,
    obj_path: &Path,
    slot: Option<&buildcache::Slot>,
    keep_asm: bool,
    tm: &mut Timings,
) -> Result<(), i32> {
    if let Some(bytes) = cached.take() {
        if let Err(e) = std::fs::write(obj_path, &bytes) {
            driver_error!("cannot write '{}': {}", obj_path.display(), e);
            return Err(2);
        }
        return Ok(());
    }
    let text = asm.unwrap_or("");
    let direct = asm_intern::get();
    if !direct || keep_asm {
        if let Err(e) = std::fs::write(asm_path, text.as_bytes()) {
            driver_error!("cannot write '{}': {}", asm_path.display(), e);
            return Err(2);
        }
        tm.mark("write .s");
    }
    if direct {
        assemble_intern(text, obj_path)?;
    } else {
        assemble(asm_path, obj_path)?;
    }
    if let Some(s) = slot {
        if objcache::save(s, obj_path) {
            buildcache::log("objsave");
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn finish(
    opts: &Options,
    path: &Path,
    target_out_manifest: Option<PathBuf>,
    asm: Option<&str>,
    object: Option<Vec<u8>>,
    link: &buildcache::LinkInfo,
    slot: Option<&buildcache::Slot>,
    tm: &mut Timings,
) -> i32 {
    let mut object = object;
    let darwin_text = asm.filter(|_| target::macos()).map(darwin::translate);
    let asm = darwin_text.as_deref().or(asm);
    if let Some(h) = &opts.header {
        let stem = Path::new(h).file_stem().and_then(|x| x.to_str()).unwrap_or(brand::CLI);
        let guard: String = format!("{}_{}_H", brand::ENV_PREFIX, stem)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
            .collect();
        if let Err(e) = std::fs::write(h, extfn::header_text(&guard).as_bytes()) {
            driver_error!("cannot write '{}': {}", h, e);
            return 2;
        }
    }
    if let Some(d) = &opts.def_file {
        let dll = opts
            .output
            .as_deref()
            .and_then(|o| Path::new(o).file_name().and_then(|x| x.to_str()))
            .unwrap_or(brand::DEFAULT_DLL)
            .to_string();
        if let Err(e) = std::fs::write(d, extfn::def_text(&dll).as_bytes()) {
            driver_error!("cannot write '{}': {}", d, e);
            return 2;
        }
    }
    let out = output_path(opts, path, target_out_manifest);
    if opts.emit == Emit::Asm {
        if let Err(e) = std::fs::write(&out, asm.unwrap_or("").as_bytes()) {
            driver_error!("cannot write '{}': {}", out.display(), e);
            return 2;
        }
        return 0;
    }

    // --- Assemble, and link only under the app profile ---
    //
    // ROUND 52 (SPEC §2): the kernel profile produces a freestanding
    // ELF OBJECT FILE. No `ld`, no `_start`, no libc contact — linking
    // happens later at the kernel build with its own linker script.
    let object_out = opts.only_object || link.kernel;
    let asm_path = out.with_extension("s");
    if object_out {
        if opts.shared {
            let so = match &opts.output {
                Some(p) => p.clone(),
                None => out.with_extension("so"),
            };
            let obj_path = so.with_extension("o");
            if let Err(code) = make_object(asm, &mut object, &asm_path, &obj_path, slot, opts.keep_asm, tm) {
                return code;
            }
            if !opts.keep_asm {
                let _ = std::fs::remove_file(&asm_path);
            }
            let r = link_shared(&obj_path, &so, link);
            let _ = std::fs::remove_file(&obj_path);
            return match r {
                Ok(()) => 0,
                Err(code) => code,
            };
        }
        let obj_path = match &opts.output {
            Some(p) => p.clone(),
            None => out.with_extension("o"),
        };
        if let Err(code) = make_object(asm, &mut object, &asm_path, &obj_path, slot, opts.keep_asm, tm) {
            return code;
        }
        tm.mark("as");
        if !opts.keep_asm {
            let _ = std::fs::remove_file(&asm_path);
        }
        tm.print();
        return 0;
    }
    let obj_path = scratch_path(&out, "o");
    let asm_path = if opts.keep_asm { asm_path } else { scratch_path(&out, "s") };
    let staged_out = scratch_path(&out, "tmp");
    if let Err(code) = check_link(link) {
        return code;
    }
    // A cached object comes from an `as` build and is linked like one.
    let linked = if asm_intern::pe_direct() && object.is_none() {
        write_pe(asm.unwrap_or(""), &asm_path, &staged_out, opts.keep_asm)
    } else {
        match make_object(asm, &mut object, &asm_path, &obj_path, slot, opts.keep_asm, tm) {
            Ok(()) => link_executable(&obj_path, &staged_out, link),
            Err(code) => Err(code),
        }
    };
    let _ = std::fs::remove_file(&obj_path);
    if !opts.keep_asm {
        let _ = std::fs::remove_file(&asm_path);
    }
    if let Err(code) = linked {
        let _ = std::fs::remove_file(&staged_out);
        return code;
    }
    if let Err(e) = std::fs::rename(&staged_out, &out) {
        let _ = std::fs::remove_file(&staged_out);
        driver_error!("cannot write '{}': {}", out.display(), e);
        return 2;
    }
    tm.mark("as + ld");
    tm.print();
    // ROUND 94: `firnc --test x.fi` builds AND runs, like every other test
    // runner. The exit code is the runner's own (0 = everything passed), so
    // a build server needs nothing but this one command.
    if opts.test_mode && !opts.no_run {
        let exe = if out.is_absolute() {
            out.clone()
        } else {
            std::path::PathBuf::from(".").join(&out)
        };
        match Command::new(&exe).status() {
            Ok(s) => return s.code().unwrap_or(70),
            Err(e) => {
                driver_error!("cannot start '{}': {}", exe.display(), e);
                return 2;
            }
        }
    }
    0
}

/// **ROUND WASM** — the end of the pipeline for `--target=wasm32-browser`.
///
/// `codegen_wasm::emit` hands back the finished binary module and its text
/// form. `--emit=asm` writes the text (the same role the assembler listing
/// plays for the two machines); everything else writes the `.wasm`. There
/// is no object file and no linker step: one Firn program is one module.
fn emit_wasm(
    opts: &Options,
    module: &fir::Module,
    path: &Path,
    target_out_manifest: Option<PathBuf>,
    tm: &mut Timings,
    store: Option<(PathBuf, String)>,
    manifest: Option<(PathBuf, String, String)>,
) -> i32 {
    if opts.test_mode {
        driver_error!("--test builds and runs a native test binary; with --target=wasm32-browser build the module and run it under a host (tools/wasm/run.mjs)");
        return 2;
    }
    if opts.only_object {
        driver_error!("--target=wasm32-browser has no object files: one program is one module (leave out -c)");
        return 2;
    }
    let outlined = wasm_outline::run(module);
    let module = outlined.as_ref().unwrap_or(module);
    let wasm_opts = wasm_threads::WasmOptions {
        names: matches!(opts.optcfg.level, opt::Level::Dev | opt::Level::DevFast)
            || std::env::var_os("FIRN_WASM_NAMES").is_some(),
        threads: opts.wasm_threads,
        max_memory_pages: opts.wasm_max_memory_pages,
    };
    let out = match codegen_wasm::emit(module, wasm_opts) {
        Ok(o) => o,
        Err(e) => {
            driver_error!("{}", e);
            return 1;
        }
    };
    tm.mark("codegen");
    if opts.stats {
        eprintln!(
            "wasm32:     {} functions, {} of them through the dispatch loop (irreducible), {} octets",
            out.funcs,
            out.dispatch_funcs,
            out.binary.len()
        );
    }
    let target = wasm_output(opts, path, target_out_manifest);
    let bytes: &[u8] = if opts.emit == Emit::Asm { out.text.as_bytes() } else { &out.binary };
    if let Err(e) = std::fs::write(&target, bytes) {
        driver_error!("cannot write '{}': {}", target.display(), e);
        return 2;
    }
    tm.mark("write .wasm");
    if let (Some((dir, key)), Emit::Exe) = (&store, opts.emit) {
        if buildcache::store_wasm(dir, key, &cacheextras::Extras::of_this_build(), &out.binary) {
            buildcache::log("store");
            if let Some((mdir, rkey, mkey)) = &manifest {
                cachemanifest::store(mdir, rkey, mkey);
            }
        }
    }
    tm.print();
    0
}

fn wasm_output(opts: &Options, path: &Path, target_out_manifest: Option<PathBuf>) -> PathBuf {
    opts.output.clone().or(target_out_manifest).unwrap_or_else(|| {
        let d = default_output(path);
        if opts.emit == Emit::Asm {
            d.with_extension("wat")
        } else {
            d.with_extension("wasm")
        }
    })
}

/// Prints all collected errors and yields the exit code.
fn report(dg: &diag::Diags) -> i32 {
    dg.print();
    if dg.is_full() && !diag_json::on() {
        eprintln!(
            "note: further errors in '{}' were suppressed ({} shown)",
            dg.file(),
            dg.count()
        );
    }
    1
}

fn default_output(input: &Path) -> PathBuf {
    let mut p = input.to_path_buf();
    p.set_extension("");
    if p.as_os_str().is_empty() {
        p = PathBuf::from("a.out");
    }
    p
}

/// Assemble only (`as --64 -o x.o x.s`) — the freestanding output.
/// `--shared`: link the object into a C-ABI shared object. Only the
/// `#[export_c]` symbols are visible (version script), calls inside the
/// library never go through the PLT (`-Bsymbolic`).
fn link_shared(obj: &Path, so: &Path, link: &buildcache::LinkInfo) -> Result<(), i32> {
    let t = target::active();
    if target::android() || matches!(t, target::Target::Wasm32Browser) {
        driver_error!("--shared builds a Linux .so (x86-64, aarch64) or a Windows DLL (x86_64-windows) only");
        return Err(2);
    }
    let names = link.exports.clone();
    if names.is_empty() {
        driver_error!("--shared: no #[export_c] function in the program");
        return Err(2);
    }
    if target::windows() {
        return link_dll(obj, so, &names);
    }
    let ver = so.with_extension("ver");
    let script = format!("{{ global: {}; local: *; }};\n", names.join("; "));
    if let Err(e) = std::fs::write(&ver, script.as_bytes()) {
        driver_error!("cannot write '{}': {}", ver.display(), e);
        return Err(2);
    }
    let soname = so.file_name().and_then(|x| x.to_str()).unwrap_or(brand::DEFAULT_SO).to_string();
    let mut cmd = Command::new(t.linker());
    cmd.arg("-shared")
        .arg("-Bsymbolic")
        .arg(format!("--version-script={}", ver.display()))
        .args(["-z", "noexecstack", "-soname"])
        .arg(&soname)
        .arg("-o")
        .arg(so)
        .arg(obj);
    for l in &link.libs {
        cmd.arg(extfn::link_lib_arg(l));
    }
    let res = cmd.status();
    let _ = std::fs::remove_file(&ver);
    match res {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => {
            driver_error!("the linker failed");
            Err(3)
        }
        Err(e) => {
            driver_error!("cannot start '{}': {}", t.linker(), e);
            Err(3)
        }
    }
}

/// `--shared --target=x86_64-windows`: a PE DLL. Exports = the Win64 thunks `win.rs` wrote under the
/// bare `#[export_c]` names, listed in a `.def` file. Entry = `win::DLL_ENTRY`.
fn link_dll(obj: &Path, dll: &Path, names: &[String]) -> Result<(), i32> {
    let def = dll.with_extension("def");
    let libname = dll.file_name().and_then(|x| x.to_str()).unwrap_or(brand::DEFAULT_DLL);
    let text = format!("LIBRARY \"{}\"\nEXPORTS\n{}\n", libname, names.iter().map(|n| format!("    {}", n)).collect::<Vec<_>>().join("\n"));
    if let Err(e) = std::fs::write(&def, text.as_bytes()) {
        driver_error!("cannot write '{}': {}", def.display(), e);
        return Err(2);
    }
    let t = target::active();
    let mut cmd = Command::new(t.linker());
    cmd.arg("--dll").arg("-e").arg(win::DLL_ENTRY).arg("--subsystem").arg("windows").arg("-o").arg(dll).arg(obj).arg(&def);
    let res = cmd.status();
    let _ = std::fs::remove_file(&def);
    match res {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => {
            driver_error!("the linker failed");
            Err(3)
        }
        Err(e) => {
            driver_error!("cannot start '{}': {}", t.linker(), e);
            Err(3)
        }
    }
}

/// Assembler text straight to the `.exe` (`pe_image.rs`).
fn write_pe(text: &str, asm_path: &Path, out: &Path, keep_asm: bool) -> Result<(), i32> {
    if keep_asm {
        if let Err(e) = std::fs::write(asm_path, text.as_bytes()) {
            driver_error!("cannot write '{}': {}", asm_path.display(), e);
            return Err(2);
        }
    }
    let image = pe_image::image(text, win::subsystem() == "windows").map_err(|e| {
        driver_error!("integrated assembler: {}", e);
        3
    })?;
    std::fs::write(out, image).map_err(|e| {
        driver_error!("cannot write '{}': {}", out.display(), e);
        2
    })
}

fn assemble_intern(text: &str, obj: &Path) -> Result<(), i32> {
    let t = target::active();
    let res = if target::windows() {
        Err(String::from(
            "the integrated assembler writes ELF objects; x86_64-windows needs PE/COFF and uses `as`",
        ))
    } else {
        match t.arch() {
            target::Arch::X86_64 => asm_x86::assemble_to_object(text),
            target::Arch::Aarch64 => asm_a64::assemble_to_object(text),
            target::Arch::Wasm32 => {
                Err(String::from("the integrated assembler has no WebAssembly target"))
            }
        }
    };
    match res {
        Ok(bytes) => match std::fs::write(obj, &bytes) {
            Ok(()) => Ok(()),
            Err(e) => {
                driver_error!("cannot write '{}': {}", obj.display(), e);
                Err(3)
            }
        },
        Err(e) => {
            driver_error!("integrated assembler: {}", e);
            Err(3)
        }
    }
}

fn assemble(asm: &Path, obj: &Path) -> Result<(), i32> {
    let t = target::active();
    if target::macos() {
        return darwin::tools::assemble(asm, obj);
    }
    if asm_intern::get() {
        return match std::fs::read_to_string(asm) {
            Ok(text) => assemble_intern(&text, obj),
            Err(e) => {
                driver_error!("cannot read '{}': {}", asm.display(), e);
                Err(3)
            }
        };
    }
    // ROUND 93 (reproducibility, ACCEPTANCE item 5): `as` builds a
    // `.debug_line` out of our `.file`/`.loc` directives and puts ITS OWN
    // working directory into it as `DW_AT_comp_dir`. Two checkouts at
    // different places therefore produced binaries that differed in
    // thousands of octets — measured with `tools/repro/run.sh`: 3,562 of
    // 6,840 octets in `package_bin`. `--debug-prefix-map` (binutils, also
    // on the aarch64 side) maps that directory to `.`, and with it the
    // artifact stops knowing where it was built.
    let map = format!("{}=.", package_world::cwd());
    let st = Command::new(t.assembler())
        .args(t.as_flags())
        .arg("--debug-prefix-map")
        .arg(&map)
        .arg("-o")
        .arg(obj)
        .arg(asm)
        .status();
    match st {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => {
            driver_error!("'{}' failed ({})", t.assembler(), s);
            Err(3)
        }
        Err(e) => {
            driver_error!(
                "cannot run '{}': {} (binutils installed?)",
                t.assembler(),
                e
            );
            Err(3)
        }
    }
}

fn check_link(link: &buildcache::LinkInfo) -> Result<(), i32> {
    if target::active() == target::Target::Aarch64 && !link.libs.is_empty() {
        // Dynamic linking exists for x86_64 only; say so instead of letting `ld` fail on dlopen/dlsym.
        driver_error!("`#[link_lib]` (dynamic linking, std.dynlib) is not supported on aarch64");
        return Err(3);
    }
    Ok(())
}

fn link_executable(obj: &Path, out: &Path, link: &buildcache::LinkInfo) -> Result<(), i32> {
    let t = target::active();
    if target::macos() {
        return darwin::tools::link(obj, out);
    }
    // `-n` (`--nmagic`) switches OFF the page alignment of the sections and
    // puts everything into ONE loadable segment. That was free as long as
    // a Firn program had nothing but `.text` and `.rodata`: one segment,
    // read + execute, smaller image.
    //
    // ROUND 89 ends that for programs with a `static`. A writable `.data`
    // in the same segment makes the WHOLE segment writable AND executable
    // -- `ld` says so out loud ("LOAD segment with RWX permissions"), and
    // worse, it would make the `.rodata` of an immutable `static`
    // writable, which is exactly the guarantee the missing `mut` is
    // supposed to buy. So: a program with a global variable or with the
    // collector's state block is linked with page aligned segments, everything else stays bit for bit what it was
    // (`tools/repro`).
    let mut cmd = Command::new(t.linker());
    if target::windows() {
        // ROUND WINDOWS. The linker gets the entry point (ours, `_start`)
        // and the subsystem, and no library at all: the import table comes
        // out of our own object file (`win.rs::idata_asm`) -- `-lkernel32`
        // never appears here, and no foreign object file enters the image.
        cmd.arg("-e").arg("_start");
        cmd.arg("--subsystem").arg(win::subsystem());
    } else if !link.libs.is_empty() && t == target::Target::X86_64 {
        // `#[link_lib(..)]` (docs/FFI.md): a dynamically linked image --
        // PT_INTERP + DT_NEEDED, so that `dlopen`/`dlsym` of libc resolve.
        // No `-n`: the loader maps page aligned segments.
        cmd.arg("-dynamic-linker").arg("/lib64/ld-linux-x86-64.so.2");
    } else if !link.statics {
        cmd.arg("-n");
    }
    cmd.arg("-o").arg(out).arg(obj);
    if !target::windows() && t == target::Target::X86_64 {
        for l in &link.libs {
            cmd.arg(extfn::link_lib_arg(l));
        }
    }
    let st = cmd.status();
    match st {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => {
            driver_error!("'{}' failed ({})", t.linker(), s);
            Err(3)
        }
        Err(e) => {
            driver_error!(
                "cannot run '{}': {} (binutils installed?)",
                t.linker(),
                e
            );
            Err(3)
        }
    }
}
