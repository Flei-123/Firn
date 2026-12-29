# Compile cache (firnc0 and firnc1)

`firnc` (firnc0) also caches `--target=wasm32-browser` (see "WebAssembly" below). `firnc` stores the generated assembler text of a successful build and, after the assembler ran, the assembled object. It reuses them when nothing that could change the output has changed. On an object hit the front end, the optimizer, the code generator and the assembler are skipped; only the linker runs (kernel objects and `-c` builds: nothing runs at all). If the object is missing the assembler text is used and the object is stored afterwards.

## Switches

| What | Effect |
|---|---|
| `--no-cache` | neither read nor write the cache |
| `FIRN_NO_CACHE=1` | same, from the environment |
| `FIRN_CACHE_DIR=<dir>` | cache location (default `~/.cache/firn`) |
| `FIRN_CACHE_MAX_MB=<n>` | size cap, default 512; the oldest entries (by last use) go first, down to 80 % of the cap; 0 keeps nothing |
| `FIRN_CACHE_LOG=1` | lines on stderr: `cache: miss`, `cache: store`, `cache: hit`, `cache: skip`, `cache: off`, plus `cache: objload` (object served) and `cache: objsave` (object stored) |

## Key

A 128-bit non-cryptographic hash (`keyhash.rs`, two chained 128-bit-multiply lanes, about 3 GB/s) over: the build id of the running compiler binary (`compiler_id.rs`), the working directory, the command line (without `-o` and `--no-cache`), every `FIRN*` environment variable (except the cache switches above), every file the module search read (path and digest of the text) and every path it probed with the answer, and the manifests of a `--package` build. A full build and a partial one (below) use the same key: taking an edit back is a hit.

## What is stored

The assembler text plus the link state that the front end would otherwise provide: kernel profile, presence of a `static`, `#[link_lib]` names, `#[export_c]` names. Entries are written to a temporary file and renamed into place, so concurrent builds see either a whole entry or none. Every entry carries its length and SHA-256; a damaged entry is a miss and is overwritten.

## Object entry

File `objects/<key>.<id>.o` next to the text entry `<key>.fc`; `<id>` = SHA-256 (16 hex digits) of the assembler identity: first line of `as --version` (`aarch64-linux-gnu-as`, `x86_64-w64-mingw32-as` per target) plus its flags, or `intern` for `--asm-intern`. A different assembler version therefore gets its own object next to the old one. The object is written only when the text entry exists, atomically, with length and checksum; a damaged object is a miss for the object only (the text entry is used and the object is rewritten; an executable built with the integrated assembler stores no text and is rebuilt). `--keep-asm` builds never load the object (they need the `.s`). The `.s` name does not enter the object (checked: identical objects under different `-o`). Text entry and object count toward the size cap and are pruned oldest first.

## Build time inputs and warnings

`__include_str`, `__env_or` and `__env_has` do not disable the cache: what was read is stored with the entry (`objects/<digest>.extras`, `cacheextras.rs`, named by the entry head) and re-checked on every hit; a changed file or value is a miss, and the objects are stored under key plus digest. Warnings are stored the same way and printed again by a hit, byte for byte. Proof: `bash tools/cache/run_edits.sh` (signature, constant, generic and inline body, imports, included file: warm equals cold in binary and diagnostics).

## Not cached

- `--emit` other than `exe` and `asm`, `--stats`, `--timings`, `--env-log`, `--header`, `--def`, `--deps-out`, `--target=wasm32-browser` with `--emit=asm` or `--test`/`-c`
- a build that ran a `comptime` block or a comptime file read (hidden inputs the key cannot see): logged as `cache: skip`
- failed builds

## Checks (`firnc check`)

A check that passed is stored as `objects/<key>.check` (`check/verdict.rs`): the key of a build (the command line contains `check`) plus the included files, variables and warnings of the entry above. The resolve manifest below serves it too, so an unchanged program is neither read into the parser nor checked. Failed checks and programs with `comptime` blocks are never stored (docs/CHECK.md). Gate: `bash tools/check/run.sh`.

## Resolve manifest (hit without reading the sources)

The key needs the content of every module, and finding the modules means lexing them for their imports (60 % of a hit on a big program). So a second small entry `objects/<rkey>.rm` maps the build identity to the full key. `rkey` = hash of compiler binary, working directory, command line (without `-o`), `FIRN*` environment, package manifests. The entry lists everything module resolution touched: every source file read (path + content hash) and every path probed with its answer (exists / does not exist, `is_file` for the platform twins and the sysroot marker). On the next build the listed files are re-hashed and the probes repeated; if all still hold, resolution would give the same file list, so the stored full key is used and the front end is skipped. If only texts changed, the key of the edited program follows from the new digests: a program built before is a hit, another one goes to the partial build. A new file that shadows an import changes a probe answer and is therefore a miss. A damaged `.rm` is a miss. Written after every successful store and after every full-key hit. Off with `--lock` / `--locked` (the lock check needs the file list). Applies to every target, not only WebAssembly.

## WebAssembly

`--target=wasm32-browser` (`--emit=exe`, the `.wasm`) is cached as `objects/<key>.wasm`: a header (`FIRNWASM3`, hidden inputs, length, checksum) and the module bytes. A hit writes the stored bytes to the `-o` path; the output is byte-identical to a cold build. Hidden build inputs do not disable the cache here, they are recorded and re-verified on every hit: each `__include_str` file (content hash) and each `__env_or` / `__env_has` read (name and value or presence). If any changed, the entry is a miss. `comptime` blocks and comptime file reads still skip the cache (`cache: skip`). The native targets keep treating `__include_str` and `__env_*` as a skip.

Measured (release firnc, `--opt-level=release-safe`, busy host, `bash tools/cache/measure_wasm.sh <cwd> <src>`): FirnFont web 6.9 s cold, 0.05 s hit (12 MB RSS instead of 965 MB); fUi gallery 3.6 s / 0.02 s; MC web scene 1.2 s / 0.01 s. A change of one file is a full rebuild of the module; the function cache (below) spares the optimizer passes.

## Proof

`bash tools/cache/run.sh`: hit and miss, byte-identity against `--no-cache` (executables, x86-64 and aarch64 assembler, kernel objects), import change, flag change, environment switch, damaged entry, size cap, eight parallel builds, unwritable cache directory, assembled object (kernel, aarch64, static, `--asm-intern`, other assembler version, damaged object, parallel builds, cap 0). firnc1 has its own cache (`lib/firnc1/cache.fi`, `cachekey.fi`, `cachefs.fi`, `cacheprune.fi`, proof `bash tools/cache/run_c1.sh`, 44 checks). Same switches, same key recipe, same file format and directory; the compiler binary is part of the key, so firnc0 and firnc1 never share entries. Differences: `<output>.s` is always written (also on a hit, firnc1 leaves it next to the output); the object identity is the SHA-256 of `/usr/bin/as` (plus `/usr/bin/ld` for split builds) and `--64`; the entry also records the split count, and a split build without a stored object is a miss; `--timings` and `--env-log` switch the cache off; the entry checksum is the same 64-bit sum as firnc0 (wrapping multiply). firnc1 has the resolve manifest too (`lib/firnc1/resolvemanifest.fi`, entry `objects/<identity>.rm`, identity = SHA-256 of compiler binary, working directory, command line and `FIRN*` environment): it lists the full key, the kernel flag, the `<exe>/../lib` search directory, every module file (size and two 64-bit sums) and every `access()` probe of the module search with its answer; a hit re-hashes the files and repeats the probes and skips lexing entirely (kmain hit: 0.60 s, 17k page faults, 185 MB -> 0.31 s, 2.7k faults, 133 MB; the rest is reading and writing the 73 MB assembler text). It is not used with `--package`, a found project manifest, `--lock`/`--locked` or stdin input. firnc0 now hashes keys with `keyhash.rs` instead of SHA-256 (firnc1 still SHA-256; the two never share entries).

`bash tools/cache/run_wasm.sh`: 48 checks for the wasm cache (hit/miss, byte identity against `--no-cache`, run under node, flag/opt-level/target/env changes, other compiler binary, include file and `__env_or` changes, damaged entry, failed build, parallel builds, cap 0, resolve manifest incl. shadowing file).

(firnc0 on kmain.fi: cold 13.8 s, text hit 4.2 s, object hit 0.6 s on a busy host).

## Function cache

The entries above are all or nothing: one changed line used to be a full rebuild. The function cache (`compiler/src/fncache/`)
remembers the three per function steps that dominate such a rebuild, so only the functions that really changed are
optimized, emitted and assembled again. It works together with the whole build cache, and also where that one is off (`--timings`,
hidden build inputs): its keys hold the functions themselves.

| Layer | What is stored | Key besides the context |
|---|---|---|
| 1 `opt_memo.rs` | the body after `opt::optimize_func` and after the late chain (`opt_late.rs`), the statistics, the "did not settle" and `ivsr` marks | the FIR of the input body; for each name it calls or addresses: length getter offset, immutable static size, "address is taken" |
| 2 `cg_memo.rs` | the x86-64 text of one function with its local float constants, panic messages and label counts (`parcodegen.rs` renumbers them when it puts the file together), the sites for the stack table; the frame size asked for the recursion budget | the FIR (phis are resolved on a miss); symbol name of every mentioned function, its source line; checked mode, collector, stack guard, panic handler |
| 3 `asm_memo.rs` | one function parsed, its own jumps settled, as runs of bytes with relocations, labels and line positions (`asm_x86/fold.rs`, `frag.rs`) | the assembler text of the function, program wide label numbers (panic messages, float pool, stack table) counted per function |

The context is a digest of the compiler binary, working directory, command line (without `-o`), `FIRN*` environment,
package manifests, `OptConfig`, target switches and profile. Why this is exact without a dependency graph: when callee G
changes, only the callers that inlined G get a different body after inlining, so only their keys miss.

Storage: one file `objects/<identity>.fnp` per build identity (`pack.rs`), read once. A build appends the entries it added
in one write. When more than a quarter of the file was of no use to a build, that build writes it anew with the entries
it used or added, through a temporary file and a rename; the size cap of the cache covers it. Every entry carries a checksum over key and payload: a damaged, truncated or foreign entry is a miss.

Not memoized: the module level phases (inline, guard split, `promote` summary), layer 2 on the serial code generator
(programs with fewer than 32 functions, Windows, aarch64), layer 3 outside the built-in x86-64 assembler, variable debug info in layer 2, and nothing at all with a
PGO profile or `FIRN_PASS_TIMINGS`.

The integrated assembler parses function by function on several threads (`asm_x86/par.rs`, `FIRN_ASM_THREADS`, same bytes as
serial). With it, an executable's text entry `<key>.fc` holds only the link state; the object next to it is all a hit needs.

### Measured without the partial build (24.12.2026, release-safe, seconds)

Base compiler of wave 25 against this cache, same session on a shared 64 core host (load 23 to 63, so read the values
as rough). "1 line" is the median of three builds after a one-line change.

| Program | cold before/after | unchanged before/after | 1 line before/after |
|---|---|---|---|
| `bin/firnc1.fi` | 11.2 / 8.8 | 0.08 / 0.08 | 11.2 / 6.1 |
| `examples/fui/notes.fi` | 10.4 / 9.7 | 10.7 / 6.8 | 10.0 / 5.9 |
| OrientOS `kernel/kmain.fi` | 152 / 98 | 92 / 53 | 111 / 60 |

### Back half with assembled functions (26.12.2026, release-safe)

`--timings` phases of a one-line rebuild on a shared 64 core host (load about 40, so read the values as rough).

| Program | assembler + linker before/after | code generator before/after |
|---|---|---|
| `bin/firnc1.fi` (median of 5) | about 1.8 / 0.45 s (`ld` alone 0.04 s) | about 0.8 / 0.44 s |
| OrientOS `kernel/kmain.fi` (2 builds) | 14 to 20 s with `as` / 2.4 to 3.6 s built in | |

A cold kernel build is not faster with the built-in assembler (37.1 s either way).

### Switches and proof

`--no-cache`, `FIRN_NO_CACHE`, `FIRN_CACHE_DIR`, `FIRN_CACHE_MAX_MB` stay valid. `FIRN_FNCACHE=0` switches all layers off,
`FIRN_FNCACHE_VERIFY=1` recomputes on every hit and aborts on any difference, `FIRN_CACHE_LOG=1` prints
`cache: fn opt hit=<n> miss=<m>` and the same for `cg` and `asm`.

`bash tools/cache/run_fn.sh`: cold, one-line change, verify, asm and object output, aarch64, switches, damaged, truncated
and foreign files, eight parallel builds; every output byte identical to `--no-cache`.
`bash tools/cache/measure_fn.sh`: cold, unchanged and one-line change times of any program.

## Partial build

The function cache still needs the FIR of every function, so the front end ran over the whole program for one changed
line. After a full build two more files stay behind: the state of `firnc check` (`objects/<key>.rc`, docs/CHECK.md) and
the program as the front end left it (`objects/<key>.fir`). A build after an edit parses, checks and lowers the changed
functions only and takes the others from there (`compiler/src/rebuild/README.md`). Where it cannot promise the program of
`--no-cache` byte for byte, it says why (`FIRN_CACHE_LOG=1`: `cache: full build: <reason>`) and runs the full build:
after a change of an import, a type, a constant, a new function, a closure. Only x86-64, optimized, `exe`, `asm` and
kernel objects. `FIRN_REBUILD=0` switches it off.

Names must not depend on what stands around a function: string constants are called after their content
(`text#<hash>`, `statics.rs`), no longer by a running number.

### Measured (28.12.2026, release-safe, seconds)

One-line change, shared 64 core host at load 70 to 95, so read the values as rough; "before" is the table above.

| Program | before | now |
|---|---|---|
| `examples/fui/notes.fi` | 5.9 | 1.0 to 1.9 |
| `bin/firnc1.fi` | 6.1 | 2.1 to 2.5 |
| OrientOS `kernel/kmain.fi` | 60 | 6.1 to 10.3 |

What is left are the phases over the whole program: inliner and `promote` (firnc1: 0.8 s), label layout and object
writing of the assembler (kernel: 1.6 s).

### Measured (29.12.2026, release-safe, seconds, medians of 7 to 9 alternating one-line builds, load 10 to 36)

origin/main `03031fde7`: `bin/firnc1.fi` 1.7 to 1.9, OrientOS `kernel/kmain.fi` 4.1 to 4.7 (built-in assembler,
`--unsafe=off`). The goal of 1.5 is not reached. Serial parts of the kernel build: inliner 1.4, partial front end 0.7,
assembler parse and layout 0.6, stack table 0.2 (0.04 with the reserved output buffer).

Beware when comparing compiler builds: with the default release profile a change of three lines moved the CPU time of
the compiler by 25 % (codegen units split differently). The same source gives the same binary, so measure an A/B with
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` on both sides. That setting, fat LTO and PGO were all no faster than the
build of `03031fde7`.

Proof: `python3 tools/cache/random_builds.py <firnc>` (random edits against `--no-cache`, in `tools/check/run.sh`),
`bash tools/cache/run_edits.sh`, `cargo test rebuild`.
