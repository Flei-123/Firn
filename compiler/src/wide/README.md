# wide

AVX2 in programs that are built for any x86-64 processor.

`vectorize*.rs` writes a loop on 256-bit vectors (`FTy::V256`) in front of its SSE2 loop. The wide
loop is entered when the program runs on a processor with AVX2 (`SimdKind::HasAvx2`) and the loop
is long enough to pay for it.

| File | What it does |
|---|---|
| `mod.rs` | which builds may contain wide loops |
| `probe.rs` | the test at `_start` and the byte that holds its result |
| `emit.rs` | the instructions as text, shared by the register path (`regalloc/emit_inst/wide.rs`) and the base path (`codegen_x86/wide.rs`) |

Rules for `V256` values: they never stay alive over a `ZeroUpper`, so `licm` and CSE leave them where
they are; memory goes through `LoadWide`/`StoreWide`, which no pass takes for sixteen octets.

`FIRN_NO_AVX2=1` builds without them. Encoding: `asm_x86/vector.rs`.
Tests: `tests/7882_wide_loops.fi`, `cargo test --release wide`, `tools/optfuzz/run.sh`.
