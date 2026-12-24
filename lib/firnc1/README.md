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

Patterns and `match`: `patparse.fi` -> `pattern.fi` (the one representation) ->
`patcheck.fi` / `matchcheck.fi` -> `matchcover.fi` (the only exhaustiveness
check) -> `patlower.fi` with `patplan.fi` and `pattests.fi`. `patstmt.fi` turns `if let`,
`while let`, `let .. else`, `let` and `for` heads into a `match`. Twins of
`compiler/src/match_*.rs` and `pattern_stmt.rs`; sequence patterns are in `patseq.fi`,
loop labels in `looplabel.fi`. Gates: `tools/langprobe` area `patterns`, `tests/754*.fi`,
`tests/neg/754*.fi`, `tests/neg/755*.fi`.

Error unions: `err.fi` (registry and layout), `errview.fi` (a set or union as an enum for `match`
and `drop`), `errpat.fi` (`Ok`/`Err`), `errshape.fi` (`{e}`), `errentry.fi` (`main` returning an
error). Twin of `compiler/src/errors/`; gate: `tools/langprobe` area `errors`.

Loop labels: `looplabel.fi` (twin of `loop_label.rs`).

Gates: `tools/diff_c0c1.sh` (includes `tools/firnc1_debt.sh`, the ratchet of
skipped tests), `tools/fixpoint.sh`, and the `tools/*_compare.sh` scripts that
compare each stage with firnc0.
