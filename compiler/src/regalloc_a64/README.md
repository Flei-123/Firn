# compiler/src/regalloc_a64

Register allocation for aarch64. Entry point: `allocate(f, folds)`, called by `layout` in `codegen_a64.rs`;
`compute_silent(module)` runs once before the first function. The result (`RaA64`) only answers questions
(`reg`, `freg`, `vreg`, `imm`, ...); the emission stays in `codegen_a64.rs`.

## Steps
1. `consts.rs`: constants one instruction can build have no slot. They get a register only when a loop uses them in a
   place without an immediate form; otherwise every use builds them.
2. `live.rs`: liveness at block borders, counting what the emitted instructions read (`crate::a64fold`).
3. `ranges.rs`: live ranges with holes. An instruction reads before it writes, so a dying operand and the result
   may share a register. Every arm of `emit_inst` has to respect that: read all operands before writing the result.
4. `classes.rs`: values joined by a copy become one class unless one is written while the other still needs the old value;
   the copy disappears.
5. `barriers.rs`: calls and safepoints, and which classes cross them.
6. `assign.rs`: the class with the highest weight per position picks first. Wishes (argument registers, `x0` for
   results) and the register of a copy partner come before the general order.
7. `collector.rs`: hides dead pointers from the conservative scan. Skipped when the program has no collector.

What ends up in the frame and is read in a loop gets a copy in front of that loop (`split::after_allocation`, shared
with x86-64) and the whole allocation runs once more (`cut_at_loops` in `codegen_a64.rs`).

## Rules that are not visible in the code
- The collector reads x19-x24 only (`gc::REG_SAVE_OFF`). A value alive where the world can stop must be there or in
  the frame.
- x9-x16 are scratch of the emitter, x16 also holds the target of an indirect call. x18 belongs to the platform.

## Tests
- `cargo test --release regalloc_a64`, tests 7110-7112, and `tools/aarch64/run.sh` (behaviour against x86-64).
- `tools/aarch64/icount/run.sh` counts instructions against gcc -O2. `FIRN_A64_RA_OFF=1` keeps every value in the
  frame, `FIRN_A64_NO_FOLD=1` switches the folding off; both narrow a miscompile down.
