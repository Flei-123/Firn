# compiler/src/spirv

`firnc --emit=spirv kernel.fi -o kernel.spv`: the one `#[compute(N)]` function of a program as a SPIR-V 1.3 compute shader
(entry point `main`, work group N x 1 x 1). Called from `frontend.rs` after the type check; it reads the typed syntax tree,
not FIR, because SPIR-V needs the structured control flow. The same function still compiles and runs on the CPU.

| file | purpose |
|---|---|
| `mod.rs` | entry (`emit`), picks the kernel, type mapping |
| `kernel.rs` | interface: invocation id, buffers, push constants |
| `helpers.rs` | called functions -> `OpFunctionCall` |
| `stmt.rs`, `flow.rs` | statements; branches, loops, short circuit |
| `expr.rs`, `operators.rs`, `convert.rs` | expressions, operator table, casts and intrinsics |
| `body.rs`, `module.rs`, `opcodes.rs` | one function's blocks and names; sections and ids; numbers |

## Kernel signature
`#[compute(64)] unsafe fn name(i: u32, ...)`: `i` is the global invocation id (x); `*T` / `*mut T` parameters are storage
buffers, bindings 0, 1, .. in order (`*T` is read only); `u32` / `i32` / `f32` parameters are push constant words in order.

## Subset
- types `bool`, `u32`, `i32`, `f32`; buffers of `u32`, `i32`, `f32`, addressed as `*(p + index)` (index `u32` / `i32`)
- `let` / `var`, `=`, `op=`, `++` / `--`, `if` / `else`, `while`, `for a..b`, `break`, `continue`, `return`, blocks
- arithmetic, `+% -% *%`, bit and shift operators, comparisons, short circuit `&&` / `||`, `as`
- calls to non-recursive functions with scalar parameters; numeric `const`; `__sqrt`, `__bits`, `__f32_from_bits`

Refused with an error: every other type (64 bit, 8/16 bit, structs, arrays, str), statics, globals, `match`, `defer`,
`for ..=`, saturating operators, labelled `break`, recursion, buffers passed to helpers.

## Where the GPU differs from the CPU
- no checks: integer overflow and lossy `as` wrap instead of panicking, buffer indices are not bounds checked
- `f32 as u32 / i32` matches the CPU inside [-2^31, 2^32), gives 0 beyond it
- `f32` `/` and `__sqrt` may differ in the last bits on real hardware (Vulkan precision rules); `+ - *` are `NoContraction`

Tests: `bash tools/spirv/run.sh` (gate `spirv`).
