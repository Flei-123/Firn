# flagreuse

Text pass at the end of the x86-64 register path: a `cmp reg, 0` directly behind
the instruction that computed `reg` is dropped and the jump reads the flags of
that instruction. A counter step written as `lea` becomes `add`/`sub` for it.

- Caller: `regalloc/driver.rs`, after `superopt`.
- `mod.rs`: finds the producer of a compare and rewrites the jump.
- `producer.rs`: which instruction leaves which flags.
- Switch for bisecting: `FIRN_NO_FLAGREUSE=1`.
- Tests: `flagreuse/tests.rs`, `tools/optfuzz/run.sh`.
