# `unsafe` in Firn (N16)

## Syntax

- `unsafe { ... }` is a block statement. Bindings declared inside do not leave the block.
- `unsafe fn name(...)` makes the whole body an unsafe context.
- `unsafe` is a contextual word: it is a keyword only before `{` (statement) or `fn` (item). It stays a legal identifier elsewhere.
- `unsafe fn` also works inside `impl` blocks.
- Both `firnc0` and `firnc1` parse and enforce both forms.

## What needs `unsafe`

A raw pointer is a `*T` / `*mut T` value the program spells or takes itself: a type it writes, `&x` kept in a variable, the `.p` of a `str`, the result of a call. Reported by `firnc0` and `firnc1` (same texts, same positions) when the mode is not `off`:

- dereference of a raw pointer: `(*p)`, `*p = v`, and `p.f` on a pointer to a struct
- raw pointer casts, in either direction: `x as *mut T`, `p as u64`, `self as u64`, `p as dyn I`
- raw pointer arithmetic: `p + n`, `p - n`, `p - q`
- indexing a raw pointer: `p[i]`
- a call of an `unsafe fn` (plain call or method call) from safe code
- an `asm(...)` block (x86-64 and aarch64)

Not a raw pointer operation, although a pointer is involved underneath:

- reaching through a reference parameter `&T` / `inout T` (`a.f`, `*a`, `a[i]`);
- reaching through a `*self` / `*mut self` receiver (`self.f`, `(*self).f`, `*self`);
- reaching through a lambda parameter whose type is not written, such as `v.sort_by(|a, b| *a > *b)`;
- `(&x) as dyn I`, the way an interface value is made;
- everything the compiler writes: interpolations, derives, slices, `for`, async frames.

The exemption holds for the parameter's own name. A copy (`let q = self`) is an ordinary raw pointer again.

Known gap: handing a raw pointer to a `&T` parameter, or calling a `*self` method on it, is not reported, although the callee reaches through it. The step that made the pointer out of an integer or another pointer type is reported.

Both compilers decide this in one place: `compiler/src/unsafe_sites.rs` and `unsafe_site*` in `lib/firnc1/sema.fi`. Tests: `tools/safety/unsafe/lent.fi` (silent) and `raw.fi` (reported); the doc gates (`tools/llmdoc/check.sh`, `tools/book/run.sh`) fail on a sample that warns without spelling a raw pointer type (`tools/safety/unsafe/stray.sh`).

A raw pointer handed to a `&T` parameter or to a `*self` / `&self` / `inout self` method is a site too: the callee reaches through it without `unsafe`.

Not covered yet: `transmute`, MMIO, `Gc[T]` internals, `unsafe` as an expression.

## Modes

`firnc --unsafe=off|warn|error`. Without the flag every site in the program's own files is a compile error; libraries (`$FIRNLIB`, `<compiler>/../lib`), dependency packages and the embedded runtime are not checked for it. `--unsafe=warn` turns it down while unmarked code is being moved over, `--unsafe=off` silences it.

- `warn`: prints `file:line:col: warning: ...` to stderr, build continues. A build that warned is not cached, otherwise a cache hit would hide the warnings.
- `error`: every site outside `unsafe` is a compile error.
- `--unsafe-scope=<path part>` (repeatable): only files whose path contains the text are checked. Without it every file is checked, including the embedded GC runtime and every library module not yet migrated, so `error` without a scope fails for almost every program today.

## Measuring

`bash tools/safety/unsafe_audit.sh [dir ...]` compiles one wrapper per `lib/<dir>/<file>.fi` in `warn` mode and prints unique sites per file. It uses the real type checker (`rawptr_audit.sh` only greps).

## Ratchet

`bash tools/safety/unsafe_ratchet.sh` fails when a `lib/` directory has more sites outside `unsafe` than `tools/safety/unsafe_baseline.txt` records. After a clean-up, `--update` lowers the baseline.

## Migration

1. Pick a module, measure it with `unsafe_audit.sh <dir>`.
2. `FIRNC=<firnc> python3 tools/safety/unsafe_mark.py lib/<dir>/<file>.fi` marks the sites and re-measures until the module is clean. A function with up to three single-line statements that need it gets `unsafe { stmt }` on those lines (no line moves); otherwise, or if the narrow form does not compile, the whole body is wrapped. The signature stays the same, so the std API gate does not change. Sites that only show up when a generic is instantiated by another module: run `AUDIT_SITES=<file> tools/safety/unsafe_audit.sh <dir>` first and give that file to the marker as `SITES_FILE=<file>`.
3. Run the tests that import the module.
4. Run `bash tools/safety/unsafe_ratchet.sh --update`: the ratchet then keeps the lower count.
5. Narrowing an `unsafe fn` into small `unsafe { }` blocks is a later cleanup, not part of the mechanical step.

## Compatibility

A migrated module contains `unsafe fn`, which compilers without this feature (older pins, the Certus fork until r68) cannot parse. Migrate only modules whose consumers build with a compiler that has `unsafe`.

## Status

- Enforced by `firnc0` and `firnc1` (`--unsafe`, `--unsafe-scope`). The markers live in the syntax tree of `firnc1` (`S_BLOCK` flag, `fn_unsafe`); `firnc0` still keeps them in a span table in `unsafety.rs`.
- Migrated: all of `lib/std/*.fi` and `lib/std/crypto/*.fi` that build on their own. `unsafe fn` is kept for `std/dict`, parts of `std/math` and `std/statx` (first round); the rest uses wrapped bodies.
- Round 2 (29.11.2026): every other library directory was marked with `unsafe_mark.py` (wrapped bodies, API unchanged) except `lib/rt`, `lib/compress*`, `lib/std/json*` (S2/P1/P2 are rebuilding them) and the `//#include` fragments (`lib/num`, `lib/str`, parts of `lib/audio`, `lib/window`, `lib/dom`, `lib/mem/core_alloc.fi`), which do not build on their own. Asm differs from before only in panic line numbers and paths.
- Round 3 (23.12.2026): `lib/docview`, `lib/mc`, `lib/media`, `lib/plat`, `lib/gpu`, `lib/window`, `lib/@linux`, `lib/db`, `lib/android` and the smaller directories are marked. `--emit=asm` before and after differs only in panic positions (1047 programs and modules).
- Round 4 (24.12.2026): `lib/firnc1` and `bin/firnc1.fi` are marked, and `lib/browser`, `lib/dom` and the `lib/mc` server, through the programs that load them (`unsafe_mark_programs.py --dir <dir> <program>...`).
- Round 5 (26.12.2026): `lib/fui`, `lib/gc`, the platform variants `lib/@<os>` (audited under their own target), `tools/` and `bench/` are marked. `lib/` stands at 0 open sites and the default is `error`.
- `warn` is the default for a program's own files. `examples/` and `tests/` are marked
  (`tools/safety/unsafe_mark_programs.py`). The frozen corpus `tests/stable/` stays unmarked on purpose: it shows that
  old programs still build, now with warnings.
- A consumer repository (Certus, OrientOS, OpenPlan) gets warnings for its own unmarked files once it builds with a
  compiler that has this default; exit code and output file do not change, and it is never an error without
  `--unsafe=error`.
- Before `--unsafe=error` can be the default: the open `lib/` sites, the include fragments and `lib/@<platform>` variants the audit does not see, `tests/stable/`, `bench/` and `tools/`, and the embedded GC runtime.
