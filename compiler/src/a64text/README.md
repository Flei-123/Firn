# a64text

Passes over the finished aarch64 assembler text, in the order `finish` runs them. Called once by `codegen_a64::emit`.

- `spill.rs`: a slot that is read right after it was written keeps the value in its register.
- `cold.rs`: the panic call of a check moves behind the next unconditional branch.
- `leaf.rs`: a function that needs neither frame nor link register loses the frame record.
- `flags.rs`: a compare that repeats the one whose flags still stand is dropped.
- `pairs.rs`: neighbouring loads or stores of neighbouring addresses become `ldp`/`stp`. A volatile access is fenced
  off by the `VOLATILE` line.

Tests: the unit tests in the files, `tests/7110_*` to `tests/7139_*`, `tools/aarch64/run.sh`.
