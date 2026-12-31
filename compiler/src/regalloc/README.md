# compiler/src/regalloc

x86-64 register allocation (linear scan over liveness intervals) and the
register-aware emission path. Design notes live in the module doc of `mod.rs`.

## Entry points (callers in `codegen_x86.rs`, `scalephi.rs`)
- `emit_func_ra` (`driver.rs`): emits one function on the register path, or
  returns `None` so `codegen_x86.rs` falls back to the stack-slot path.
- `frame_bytes` (`driver.rs`), `allocate` (`linear_scan/mod.rs`), `loop_depth` (`loops.rs`).

## Modules
- Analysis: `liveness.rs`, `loops.rs`, `cells.rs`, `intervals.rs`, `regs.rs`, `op_class.rs`.
- Allocation: `linear_scan/` -> `result.rs` (`Alloc`), `frame.rs` (layout, compaction).
  `linear_scan/mod.rs` holds the shared state (`Scan`) and the order of the phases: `coalesce.rs`,
  `candidates.rs`, `int_registers.rs` / `float_registers.rs`, `cell_alias.rs`, `call_saves.rs`.
- Emission: `driver.rs` -> `emit_func.rs` -> `block_order.rs`, `emit_block.rs`, `emit_inst/` (dispatch in
  `mod.rs`, one file per kind of instruction),
  with helpers `context.rs` (`Ra`), `address.rs`, `cmp_branch.rs`, `test_fuse.rs`, `emit_bin.rs`,
  `checked_ops.rs`, `checked_mul.rs`, `div_const.rs`, `shift.rs`, `moves.rs`, `inline_asm.rs` (clobbers and emission of `asm(...)`), `platform_ops.rs`, `load_op.rs`, `checked_load_op.rs`, `nocode.rs`;
  text peepholes in `peephole.rs`.
- Siblings share items through `use super::*;` (`mod.rs` glob-imports every submodule).

## Tests / gates
- `cargo test --release` in `compiler/` (unit tests in `tests.rs`).
- Codegen must stay byte-identical: compare `firnc --emit=asm` output against a base build.
