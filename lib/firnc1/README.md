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

Interfaces: `iface` (registry, checks, `dyn I`), `ifacegen` (contract of generic interface
methods), `genmethod` (solves them per call), `assoc` (associated types).

`for` over a value: `forloop` (rewrites the marker once the type is known), `forcount`
(counting loop), `fortree` (tree helpers), `chainscan` (which iteration libraries to
load), `oncall` (methods made per call). Twin of `compiler/src/forloop/`; tests
`tests/75??_*.fi`.

Gates: `tools/diff_c0c1.sh` (includes `tools/firnc1_debt.sh`, the ratchet of
skipped tests), `tools/fixpoint.sh`, and the `tools/*_compare.sh` scripts that
compare each stage with firnc0.
