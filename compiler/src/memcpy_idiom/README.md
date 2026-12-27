# compiler/src/memcpy_idiom

Loop idiom pass: a hand written forward copy loop becomes `Op::MemCopy`, plus the x86-64 code for block copies.

## Entry points
- `recognise` (called by `opt.rs`, pass name `memcpy`).
- `emit_rep`, `emit_copy_mem` (called by `codegen_x86.rs` and `regalloc/emit_inst/`).

## Modules
`pattern.rs` (what counts as a copy loop), `rewrite.rs` (the replacement), `emit.rs` (x86-64).

## Tests / gates
`tests/77*_copy_*`, `tools/optfuzz`.
