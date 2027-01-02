# tools/cache

Proofs and measurements for the compile caches (docs/CACHE.md). Callers: by hand and in merge gates after a change to
`buildcache.rs`, `cacheextras.rs`, `objcache.rs`, `cachemanifest.rs`, `fncache/`, `rebuild/` or `lib/firnc1/cache*.fi`.

| Script | What it does |
|---|---|
| `run.sh` | whole build cache of firnc0 (text, object, manifest) |
| `run_fn.sh` | function cache: byte identity with `--no-cache` and with the serial assembler, verify mode, damaged/foreign entries, parallel builds |
| `run_wasm.sh` | wasm output cache |
| `run_edits.sh` | warm = cold after edits of signatures, constants, generic/inline bodies, imports, included files and attributes carried over a `static`/`const` (`edits/`) |
| `random_builds.py <firnc> [rounds] [seed] [main]` | partial build (`compiler/src/rebuild/`): random edits, every program byte identical to `--no-cache` |
| `run_c1.sh` | cache of firnc1 |
| `verify_corpus.sh` | `FIRN_FNCACHE_VERIFY=1` over every program in `tests/` (long, start through `bin/heavy`) |
| `measure_fn.sh` | cold, unchanged and one-line change times of any program |
| `measure_wasm.sh` | wasm cache times |

`cases/kernel_instructions.s` is the list `cargo test asm_x86::system` compares with GNU `as`. `cases/` also holds the small programs of `run.sh`; `run_fn.sh` also uses `tests/7680_fncache_effects.fi`.
