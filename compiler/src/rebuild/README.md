# rebuild: a build after a small change

After a full build two files stay behind: the state of `../recheck/` (`.rc`) and the program as the front end left it
(`.fir`): every function before the optimizer, and the registries the back end reads. After an edit

1. `recheck` parses, checks and lowers the changed functions only,
2. `merge.rs` puts them in place of the old ones and moves the line numbers of the others,
3. optimizer, code generator and assembler run as always and find the unchanged functions in the function cache
   (`../fncache/`).

The program that comes out is byte identical to `--no-cache`. `merge` returns a reason when it cannot promise that, and
the full build runs instead (`FIRN_CACHE_LOG=1`: `cache: full build: <reason>`).

| File | Task |
|---|---|
| `mod.rs` | `can_follow`, `follow`, `remember`; called by `main.rs` |
| `kept.rs` | the `.fir` file; bodies are decoded only when they are needed |
| `tables.rs` | the registries: statics, method tables, collector types, extern symbols, function values |
| `merge.rs` | the edited program from both halves |

A full build is needed when an import, a type, a constant or another declaration that is no function changes, a function
is new, a changed function contains a closure, or an instance of a generic may no longer be needed.

A registry the front end fills and the back end reads belongs into `tables.rs`. `FIRN_REBUILD=0` switches the folder off.
Tests: `cargo test rebuild`, `python3 tools/cache/random_builds.py <firnc>` (random edits against `--no-cache`),
`bash tools/cache/run_edits.sh`.
