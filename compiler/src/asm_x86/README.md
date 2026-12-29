# asm_x86: the built-in x86-64 assembler

Turns the text of `codegen_x86` into the bytes GNU `as` would write. Entry: `../asm_x86.rs` (`assemble`,
`assemble_to_object`), called by `main.rs` and `pe_image.rs`.

| File | What it does |
|---|---|
| `par.rs` | cuts the text into functions (and the tail tables) and parses them on several threads |
| `frag.rs` | one function as a function cache entry (`fncache/asm_memo.rs`); program wide label numbers counted per function |
| `fold.rs` | settles the jumps inside a function and joins its pieces into position independent runs |
| `exits.rs` | finds folded functions whose jumps out may still be short; those stay unfolded |
| `relax.rs` | the length of every jump and distance and the place of every label |
| `layout.rs` | the pass over the whole text: symbols, section bytes |
| `system.rs` | privileged and system instructions of kernel code |
| `vector.rs` | the VEX/EVEX instructions `lib/` writes by hand and those of the wide loops (`wide/`) |

`FIRN_ASM_THREADS=1` takes the serial path without folding or cache: it is the reference the others must equal.

Tests: `cargo test --release asm_x86` (needs binutils: `system.rs` compares with `as`, list in
`tools/cache/cases/kernel_instructions.s`), `tools/cache/run_fn.sh`, `tests/7760_fragment_assembly.fi`.
