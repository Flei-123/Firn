# compiler/src/a64fold

Finds FIR instructions that aarch64 can do as part of the instruction that reads their result. `Folds::analyse` runs in
`layout` (`codegen_a64.rs`) before the register allocation. Nothing is rewritten: the emitter asks at the consumer how
to spell an operand, and `Folds::reads` tells the allocator which values that consumer really reads.

- `address.rs`: `[base, #imm]`, `[base, index, lsl #k]`, `[base, w, sxtw #k]`
- `operand.rs`: shifted and widened operands, `madd`, `msub`, `ubfx`, `csinc`
- `width.rs`: values whose upper bits are known to be zero, so that a widening is no instruction
- `mod.rs`: compares a `select` evaluates itself, locals addressed from `sp`, results nobody reads any more
- `facts.rs`: definitions, use counts and constants the rules ask for

An operand moves to a later place, so every rule has to prove with `Facts::unchanged` that it still holds the same
value there. Functions with secrets are left alone (SPEC §9.2).

Tests: 7110, 7112 and `tools/aarch64/run.sh`. `FIRN_A64_NO_FOLD=1` switches the module off.
