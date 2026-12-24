# firnc1

The second compiler for Firn, written in Firn. It has to accept the same
programs as `compiler/` (firnc0), reject the same ones with the same messages,
and compile itself.

Entry point: `bin/firnc1.fi` (module loader, pipeline, link step). `bin/*.fi`
are symlinks into this folder; a new module needs one.

The stage dump tools (`bin/*dump.fi`) share their front end in `dumpfront.fi`:
a registry the parser needs is set up there, never in one tool only.

Pipeline: `lexer` (text passes: `derive*`, `csalias`, `prelude`, `genspan`) ->
`parser` (and `async*` for `async fn`) -> `mono` -> `sema` -> `lower` -> `fir` ->
`opt*` -> `codegen` -> `outstage` (`as`, `ld`).

Keys and small comfort: `indexsugar.fi` (`a[i]`, `a[i] = v`, `a op= b`, the
`std.map` key intrinsics; called from `sema.fi`), `localfn.fi` and `privacy.fi`
(`fn` in `fn` and `priv`; filled by `parser.fi`). Tests: `tests/764*.fi`,
`tests/neg/765*.fi`.

Gates: `tools/diff_c0c1.sh` (includes `tools/firnc1_debt.sh`, the ratchet of
skipped tests), `tools/fixpoint.sh`, and the `tools/*_compare.sh` scripts that
compare each stage with firnc0.
