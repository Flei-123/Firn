# fncache

Per function cache of firnc0: after an edit only the changed functions go through the optimizer and the code generator
again (docs/CACHE.md, "Function cache").

| File | Task |
|---|---|
| `mod.rs` | session (`open` before the optimizer, `close` after the assembler), switches, counters |
| `opt_memo.rs` | layer 1: memo of `opt::optimize_func` |
| `cg_memo.rs` | layer 2: memo of the function emission of `parcodegen.rs` |
| `asm_memo.rs` | layer 3: memo of the assembled form of one function (`asm_x86/frag.rs`) |
| `pack.rs` | the file of one build identity: load, lookup, append or write anew |
| `mapped.rs` | that file as bytes, mapped instead of read |
| `wire.rs`, `fir_codec.rs` | binary form of the FIR; the encoded function is also its key input |

Entry points: `main.rs` (`fncache_open`, `fncache::close`), `opt.rs::optimize_func`, `parcodegen.rs::emit_all`, `asm_x86/par.rs`.

Rule when a pass or the x86 emitter starts to ask a new program wide question about a function: put the answer into
`opt_memo::facts`, `cg_memo::facts` or the context string. Proof: `bash tools/cache/run_fn.sh`, unit tests
`cargo test --release fncache`, and `FIRN_FNCACHE_VERIFY=1` over `tests/`.
